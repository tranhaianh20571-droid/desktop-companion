use crate::plugin_registry::SidecarEndpoint;
use reqwest::header::CONTENT_TYPE;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

pub struct SidecarSpec {
    pub plugin_id: String,
    pub command: PathBuf,
    pub args: Vec<String>,
    pub health_path: String,
    pub data_dir: PathBuf,
    pub log_file: PathBuf,
    pub endpoints: Vec<SidecarEndpoint>,
    pub max_in_flight: usize,
}

pub(crate) struct Sidecar {
    child: Child,
    job: usize,
    token: String,
    port: u16,
    health_path: String,
    endpoints: Vec<SidecarEndpoint>,
    max_in_flight: usize,
}

#[derive(Default)]
pub struct SidecarState(
    pub(crate) Mutex<HashMap<String, Sidecar>>,
    pub(crate) Mutex<HashSet<String>>,
    pub(crate) Mutex<HashMap<String, usize>>,
    pub(crate) Mutex<HashMap<String, String>>,
);

/// Sidecar and transport errors travel as a JSON string in the command error
/// channel, so old plugins that only print the message keep working while the
/// new transport can parse `code`/`retryable`.
pub(crate) fn rpc_error(code: &str, message: &str, retryable: bool) -> String {
    json!({ "code": code, "message": message, "retryable": retryable }).to_string()
}

fn code_retryable(code: &str) -> bool {
    matches!(code, "timeout" | "refused" | "busy" | "database_missing" | "database_busy" | "upstream_error")
}

fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    drop(listener);
    Ok(port)
}

fn create_job() -> Result<usize, String> {
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).map_err(|error| error.to_string())?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .map_err(|error| error.to_string())?;
        Ok(job.0 as usize)
    }
}

fn assign_job(job: usize, pid: u32) -> Result<(), String> {
    unsafe {
        let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid)
            .map_err(|error| error.to_string())?;
        let result = AssignProcessToJobObject(HANDLE(job as *mut _), process)
            .map_err(|error| error.to_string());
        let _ = CloseHandle(process);
        result
    }
}

fn close_job(job: usize) {
    unsafe {
        let _ = CloseHandle(HANDLE(job as *mut _));
    }
}

/// One interpreter to try for a Python script sidecar. The list is ordered:
/// the windowless runtime comes first when it is a real file next to the
/// configured `python.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LaunchCandidate {
    program: PathBuf,
}

fn is_python_script(command: &Path) -> bool {
    command
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("py"))
}

/// Zero-byte files are Microsoft Store / app-execution alias stubs, not real
/// interpreters, so they never qualify as an executable candidate.
fn is_real_executable(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

fn is_app_alias_dir(dir: &Path) -> bool {
    dir.components().any(|component| {
        component
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("WindowsApps")
    })
}

fn same_program(left: &Path, right: &Path) -> bool {
    if let (Ok(left), Ok(right)) = (fs::canonicalize(left), fs::canonicalize(right)) {
        return left == right;
    }
    if cfg!(windows) {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

/// On Windows a path without an extension is resolved with `.exe` appended.
/// Return that form when it differs, so an extensionless `PYTHON=python` or
/// `C:\Python311\python` finds the real `python.exe` and its sibling.
fn with_windows_exe_suffix(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if path.extension().is_none() {
            let mut candidate = path.as_os_str().to_os_string();
            candidate.push(".exe");
            return Some(PathBuf::from(candidate));
        }
    }
    let _ = path;
    None
}

/// Resolve the configured interpreter into a real file. A bare `python` or
/// `python.exe` is looked up in PATH (with `.exe` appended on Windows when
/// needed) because only then can its sibling `pythonw.exe` be inspected;
/// app-execution alias directories and empty stubs are skipped so they cannot
/// shadow a real installation.
fn resolve_interpreter(raw: &str, path_env: Option<&OsStr>) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return PathBuf::from("python.exe");
    }
    let configured = Path::new(trimmed);
    let has_separator = trimmed.contains('\\') || trimmed.contains('/');
    if configured.is_absolute() || has_separator {
        if is_real_executable(configured) {
            return configured.to_path_buf();
        }
        if let Some(with_exe) = with_windows_exe_suffix(configured) {
            if is_real_executable(&with_exe) {
                return with_exe;
            }
        }
        return configured.to_path_buf();
    }
    if let Some(path_env) = path_env {
        let windows_name = with_windows_exe_suffix(Path::new(trimmed));
        for dir in std::env::split_paths(path_env) {
            if dir.as_os_str().is_empty() || is_app_alias_dir(&dir) {
                continue;
            }
            let candidate = dir.join(trimmed);
            if is_real_executable(&candidate) {
                return candidate;
            }
            if let Some(name) = &windows_name {
                let candidate = dir.join(name);
                if is_real_executable(&candidate) {
                    return candidate;
                }
            }
        }
    }
    configured.to_path_buf()
}

fn configured_python() -> PathBuf {
    let raw = std::env::var("PYTHON")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "python.exe".to_string());
    resolve_interpreter(&raw, std::env::var_os("PATH").as_deref())
}

fn is_canonical_console_python(interpreter: &Path) -> bool {
    interpreter
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("python.exe")
                || (cfg!(windows) && name.eq_ignore_ascii_case("python"))
        })
}

/// Pick the ordered launch candidates for a Python interpreter plus an
/// optional human-readable reason when the windowless sibling was skipped.
/// Only `python.exe` (or an extensionless `python` on Windows) is replaced
/// with its same-directory `pythonw.exe`; explicit `pythonw.exe`, versioned
/// names such as `python3.exe`, and custom interpreters keep exactly what the
/// user chose.
fn python_candidate_plan(interpreter: &Path) -> (Vec<LaunchCandidate>, Option<String>) {
    let mut candidates = Vec::new();
    let mut skipped_windowless = None;
    if is_canonical_console_python(interpreter) {
        match interpreter
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            Some(parent) => {
                let windowless = parent.join("pythonw.exe");
                if !same_program(&windowless, interpreter) {
                    if is_real_executable(&windowless) {
                        candidates.push(LaunchCandidate {
                            program: windowless,
                        });
                    } else {
                        skipped_windowless = Some(match fs::metadata(&windowless) {
                            Ok(meta) if meta.is_file() && meta.len() == 0 => format!(
                                "{} next to {} is a zero-byte stub; using {}",
                                windowless.display(),
                                interpreter.display(),
                                interpreter.display()
                            ),
                            Ok(meta) if !meta.is_file() => format!(
                                "{} next to {} is not a file; using {}",
                                windowless.display(),
                                interpreter.display(),
                                interpreter.display()
                            ),
                            Ok(_) => format!(
                                "{} next to {} is not executable; using {}",
                                windowless.display(),
                                interpreter.display(),
                                interpreter.display()
                            ),
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => format!(
                                "{} missing next to {}; using {}",
                                windowless.display(),
                                interpreter.display(),
                                interpreter.display()
                            ),
                            Err(error) => format!(
                                "{} next to {} is unusable ({error}); using {}",
                                windowless.display(),
                                interpreter.display(),
                                interpreter.display()
                            ),
                        });
                    }
                }
            }
            None => {
                skipped_windowless = Some(format!(
                    "pythonw.exe sibling unavailable for {}; using {}",
                    interpreter.display(),
                    interpreter.display()
                ));
            }
        }
    }
    candidates.push(LaunchCandidate {
        program: interpreter.to_path_buf(),
    });
    (candidates, skipped_windowless)
}

#[cfg(test)]
fn python_candidates(interpreter: &Path) -> Vec<LaunchCandidate> {
    python_candidate_plan(interpreter).0
}

/// Build the Python candidate list and record why `pythonw.exe` was skipped
/// when the console interpreter is used directly. The log carries only the
/// program name/path and the reason, never the sidecar token.
fn python_candidates_logged(interpreter: &Path, host_log: &Path) -> Vec<LaunchCandidate> {
    let (candidates, skipped_windowless) = python_candidate_plan(interpreter);
    if let Some(reason) = skipped_windowless {
        append_host_log(
            host_log,
            &format!("sidecar windowless runtime skipped: {reason}"),
        );
    }
    candidates
}

/// Append a host-side line to the sidecar stdio log. Only startup decisions
/// land here; child output keeps using the same file through inherited
/// handles.
fn append_host_log(path: &Path, message: &str) {
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[host] {message}");
    }
}

/// Walk the ordered candidates until one completes spawn, job assignment,
/// token hand-off and health checks. A failed attempt is expected to have
/// cleaned up after itself; the next candidate is logged before it is tried.
fn run_candidates<F>(
    candidates: &[LaunchCandidate],
    host_log: &Path,
    mut attempt: F,
) -> Result<usize, String>
where
    F: FnMut(&LaunchCandidate) -> Result<(), String>,
{
    if candidates.is_empty() {
        return Err("no sidecar interpreter candidates".to_string());
    }
    let mut last_error = String::new();
    for (index, candidate) in candidates.iter().enumerate() {
        match attempt(candidate) {
            Ok(()) => {
                append_host_log(
                    host_log,
                    &format!("sidecar started via {}", candidate.program.display()),
                );
                return Ok(index);
            }
            Err(error) => {
                last_error = error;
                match candidates.get(index + 1) {
                    Some(next) => append_host_log(
                        host_log,
                        &format!(
                            "sidecar launch via {} failed: {}; falling back to {}",
                            candidate.program.display(),
                            last_error,
                            next.program.display()
                        ),
                    ),
                    None => append_host_log(
                        host_log,
                        &format!(
                            "sidecar launch via {} failed: {}; no fallback left",
                            candidate.program.display(),
                            last_error
                        ),
                    ),
                }
            }
        }
    }
    Err(last_error)
}

/// One process-wide blocking client so every sidecar call reuses the same
/// loopback connection pool instead of spawning a fresh runtime per request.
/// Built without system proxy detection: loopback traffic must never be sent
/// through a user-configured proxy. A failed build is not cached, so a later
/// call can retry instead of wedging the `OnceLock` forever.
fn shared_client() -> Result<&'static reqwest::blocking::Client, String> {
    static SHARED_CLIENT: OnceLock<Mutex<Option<&'static reqwest::blocking::Client>>> =
        OnceLock::new();
    let slot = SHARED_CLIENT.get_or_init(|| Mutex::new(None));
    let mut guard = slot
        .lock()
        .map_err(|_| "sidecar http client state poisoned".to_string())?;
    if let Some(client) = *guard {
        return Ok(client);
    }
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .build()
        .map_err(|error| error.to_string())?;
    let client: &'static reqwest::blocking::Client = Box::leak(Box::new(client));
    *guard = Some(client);
    Ok(client)
}

fn health_once(port: u16, token: &str, path: &str) -> Result<Value, String> {
    let client = shared_client()?;
    let response = client
        .get(format!("http://127.0.0.1:{port}{path}"))
        .header("X-Token", token)
        .timeout(Duration::from_millis(700))
        .send()
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("health status {}", response.status()));
    }
    response.json::<Value>().map_err(|error| error.to_string())
}

fn stop_sidecar(sidecar: &mut Sidecar) {
    if let Some(stdin) = sidecar.child.stdin.as_mut() {
        let _ = stdin.write_all(b"shutdown\n");
        let _ = stdin.flush();
    }
    // The todo sidecar stops its collector (readers, OneBot, attachments) on
    // shutdown and may need several seconds before it exits. Give it a real
    // grace period instead of killing it after 2s.
    for _ in 0..100 {
        match sidecar.child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    if matches!(sidecar.child.try_wait(), Ok(None)) {
        let _ = sidecar.child.kill();
        let _ = sidecar.child.wait();
    }
    close_job(sidecar.job);
}

fn build_args(spec: &SidecarSpec, port: u16) -> Vec<String> {
    let log = spec.log_file.to_string_lossy().to_string();
    let data = spec.data_dir.to_string_lossy().to_string();
    spec.args
        .iter()
        .map(|arg| {
            arg.replace("${port}", &port.to_string())
                .replace("${logFile}", &log)
                .replace("${dataDir}", &data)
                .replace("${pluginId}", &spec.plugin_id)
        })
        .collect()
}

const HOST_LOG_LIMIT: u64 = 4 * 1024 * 1024;

/// The host captures the child's stdout/stderr into its own file. The sidecar
/// keeps writing its own `${logFile}`, so the two never share a handle.
fn rotate_host_log(path: &Path) {
    if fs::metadata(path).map(|meta| meta.len() > HOST_LOG_LIMIT).unwrap_or(false) {
        let rotated = path.with_extension("log.1");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(path, rotated);
    }
}

fn spawn_sidecar(spec: &SidecarSpec, candidate: &LaunchCandidate) -> Result<Sidecar, String> {
    let host_log = spec.log_file.with_file_name("host-stdio.log");
    let stdout = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&host_log)
        .map_err(|error| format!("host log open failed: {error}"))?;
    let stderr = stdout
        .try_clone()
        .map_err(|error| format!("host log clone failed: {error}"))?;
    let port = free_port()?;
    let mut command = if is_python_script(&spec.command) {
        let mut command = Command::new(&candidate.program);
        command.arg(&spec.command);
        command
    } else {
        Command::new(&spec.command)
    };
    // Python is a console program; without CREATE_NO_WINDOW a GUI host pops
    // a terminal window every time the sidecar starts. `pythonw.exe` has no
    // console at all, and the flag is harmless for it.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);

    command
        .args(build_args(spec, port))
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));

    let mut child = command.spawn().map_err(|error| {
        format!(
            "sidecar spawn failed via {}: {error}",
            candidate.program.display()
        )
    })?;
    let job = match create_job() {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("sidecar job creation failed: {error}"));
        }
    };
    if let Err(error) = assign_job(job, child.id()) {
        let _ = child.kill();
        let _ = child.wait();
        close_job(job);
        return Err(format!("sidecar job assignment failed: {error}"));
    }

    let token = format!("sidecar-{}-{}", std::process::id(), port);
    let Some(stdin) = child.stdin.as_mut() else {
        let _ = child.kill();
        let _ = child.wait();
        close_job(job);
        return Err("sidecar stdin unavailable".into());
    };
    if let Err(error) = stdin
        .write_all(format!("{token}\n").as_bytes())
        .and_then(|_| stdin.flush())
    {
        let _ = child.kill();
        let _ = child.wait();
        close_job(job);
        return Err(format!("sidecar stdin unavailable: {error}"));
    }

    let mut last = String::new();
    for _ in 0..50 {
        if let Ok(Some(status)) = child.try_wait() {
            last = format!("sidecar process exited early: {status}");
            break;
        }
        match health_once(port, &token, &spec.health_path) {
            Ok(_) => {
                return Ok(Sidecar {
                    child,
                    job,
                    token,
                    port,
                    health_path: spec.health_path.clone(),
                    endpoints: spec.endpoints.clone(),
                    max_in_flight: spec.max_in_flight,
                });
            }
            Err(error) => {
                last = error;
                if let Ok(Some(status)) = child.try_wait() {
                    last = format!("sidecar process exited early: {status}: {last}");
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }

    let mut failed = Sidecar {
        child,
        job,
        token,
        port,
        health_path: spec.health_path.clone(),
        endpoints: spec.endpoints.clone(),
        max_in_flight: spec.max_in_flight,
    };
    stop_sidecar(&mut failed);
    Err(format!("sidecar health failed: {last}"))
}

fn start(app: &AppHandle, spec: &SidecarSpec) -> Result<(), String> {
    if !spec.command.is_file() {
        return Err(format!("sidecar command missing: {}", spec.command.display()));
    }
    fs::create_dir_all(&spec.data_dir).map_err(|error| error.to_string())?;
    if let Some(parent) = spec.log_file.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let host_log = spec.log_file.with_file_name("host-stdio.log");
    rotate_host_log(&host_log);
    let candidates = if is_python_script(&spec.command) {
        python_candidates_logged(&configured_python(), &host_log)
    } else {
        vec![LaunchCandidate {
            program: spec.command.clone(),
        }]
    };
    let state = app.state::<SidecarState>();
    run_candidates(&candidates, &host_log, |candidate| {
        let sidecar = spawn_sidecar(spec, candidate)?;
        let mut sidecars = match state.0.lock() {
            Ok(sidecars) => sidecars,
            Err(_) => {
                let mut orphan = sidecar;
                stop_sidecar(&mut orphan);
                return Err("sidecar state poisoned".to_string());
            }
        };
        sidecars.insert(spec.plugin_id.clone(), sidecar);
        Ok(())
    })
    .map(|_| ())
}

pub fn ensure(app: &AppHandle, spec: &SidecarSpec) -> Result<(), String> {
    let should_start = {
        let state = app.state::<SidecarState>();
        let mut map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
        let should = match map.get_mut(&spec.plugin_id) {
            Some(sidecar) => !matches!(sidecar.child.try_wait(), Ok(None)),
            None => true,
        };
        if should {
            if let Some(mut sidecar) = map.remove(&spec.plugin_id) {
                stop_sidecar(&mut sidecar);
            }
        }
        should
    };
    if !should_start {
        return Ok(());
    }
    let state = app.state::<SidecarState>();
    // Single-flight: only one caller starts this plugin's sidecar. Concurrent
    // opens, retries and restarts wait for that starter instead of spawning
    // additional processes with their own ports.
    let leader = state
        .1
        .lock()
        .map_err(|_| "sidecar state poisoned")?
        .insert(spec.plugin_id.clone());
    if !leader {
        for _ in 0..120 {
            {
                let mut map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
                if let Some(sidecar) = map.get_mut(&spec.plugin_id) {
                    if matches!(sidecar.child.try_wait(), Ok(None)) {
                        return Ok(());
                    }
                }
            }
            let still_starting = state
                .1
                .lock()
                .map(|set| set.contains(&spec.plugin_id))
                .unwrap_or(false);
            if !still_starting {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        return Ok(());
    }
    let result = start(app, spec);
    if let Ok(mut starting) = state.1.lock() {
        starting.remove(&spec.plugin_id);
    };
    if let Ok(mut errors) = state.3.lock() {
        match &result {
            Ok(()) => {
                errors.remove(&spec.plugin_id);
            }
            Err(error) => {
                errors.insert(spec.plugin_id.clone(), error.clone());
            }
        }
    };
    result
}

pub fn status(app: &AppHandle, plugin_id: &str) -> Result<Value, String> {
    let state = app.state::<SidecarState>();
    let starting = state
        .1
        .lock()
        .map(|set| set.contains(plugin_id))
        .unwrap_or(false);
    let last_error = state
        .3
        .lock()
        .ok()
        .and_then(|errors| errors.get(plugin_id).cloned());
    let mut map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
    match map.get_mut(plugin_id) {
        Some(sidecar) => match sidecar.child.try_wait() {
            Ok(None) => Ok(json!({
                "running": true,
                "state": "running",
                "plugin_id": plugin_id,
                "pid": sidecar.child.id(),
                "port": sidecar.port,
                "lastError": last_error,
            })),
            _ => Ok(json!({
                "running": false,
                "state": if starting { "starting" } else { "stopped" },
                "plugin_id": plugin_id,
                "lastError": last_error,
            })),
        },
        None => Ok(json!({
            "running": false,
            "state": if starting { "starting" } else { "stopped" },
            "plugin_id": plugin_id,
            "lastError": last_error,
        })),
    }
}

/// Stop the running sidecar and start it again. The UI retry path calls this
/// instead of closing and reopening a window.
pub fn restart(app: &AppHandle, spec: &SidecarSpec) -> Result<(), String> {
    {
        let state = app.state::<SidecarState>();
        let mut map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
        if let Some(mut sidecar) = map.remove(&spec.plugin_id) {
            stop_sidecar(&mut sidecar);
        }
    }
    ensure(app, spec)
}

pub fn health(app: &AppHandle, plugin_id: &str) -> Result<Value, String> {
    let (port, token, path) = {
        let state = app.state::<SidecarState>();
        let map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
        let sidecar = map
            .get(plugin_id)
            .ok_or_else(|| format!("sidecar is not running: {plugin_id}"))?;
        (
            sidecar.port,
            sidecar.token.clone(),
            sidecar.health_path.clone(),
        )
    };
    health_once(port, &token, &path)
}

pub fn call(
    app: &AppHandle,
    plugin_id: &str,
    endpoint_id: &str,
    params: Value,
) -> Result<Value, String> {
    let (port, token, endpoint, max_in_flight, exempt) = {
        let state = app.state::<SidecarState>();
        let map = state.0.lock().map_err(|_| rpc_error("not_running", "sidecar state poisoned", false))?;
        let sidecar = map.get(plugin_id).ok_or_else(|| {
            rpc_error("not_running", &format!("sidecar is not running: {plugin_id}"), false)
        })?;
        let endpoint = sidecar
            .endpoints
            .iter()
            .find(|endpoint| endpoint.id == endpoint_id)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    "endpoint_not_allowed",
                    &format!("endpoint not allowed: {endpoint_id}"),
                    false,
                )
            })?;
        let exempt = endpoint.path == sidecar.health_path;
        (
            sidecar.port,
            sidecar.token.clone(),
            endpoint,
            sidecar.max_in_flight.max(1),
            exempt,
        )
    };

    if !exempt {
        let state = app.state::<SidecarState>();
        let mut counts = state
            .2
            .lock()
            .map_err(|_| rpc_error("not_running", "sidecar state poisoned", false))?;
        let count = counts.entry(plugin_id.to_string()).or_insert(0);
        if *count >= max_in_flight {
            return Err(rpc_error("busy", "too many in-flight requests", true));
        }
        *count += 1;
    }

    let result = call_inner(port, &token, &endpoint, params);

    if !exempt {
        let state = app.state::<SidecarState>();
        if let Ok(mut counts) = state.2.lock() {
            if let Some(count) = counts.get_mut(plugin_id) {
                *count = count.saturating_sub(1);
            }
        };
    }
    result
}

fn call_inner(
    port: u16,
    token: &str,
    endpoint: &SidecarEndpoint,
    params: Value,
) -> Result<Value, String> {
    let uses_path_id = endpoint.path.contains("{id}");
    let mut path = endpoint.path.clone();
    if uses_path_id {
        if let Some(id) = params.get("id").and_then(Value::as_str) {
            if !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
                return Err(rpc_error("invalid_request", "invalid endpoint id parameter", false));
            }
            path = path.replace("{id}", id);
        }
    }

    let client = shared_client().map_err(|error| rpc_error("transport", &error, false))?;
    let url = format!("http://127.0.0.1:{port}{path}");
    let timeout = Duration::from_millis(endpoint.timeout_ms);
    let mut request = if endpoint.method == "POST" {
        let mut body = params.clone();
        // Only a declared `{id}` path consumes the id; other endpoints keep the
        // body intact (the preview id in `ai.send` used to disappear here).
        if uses_path_id {
            if let Some(object) = body.as_object_mut() {
                object.remove("id");
            }
        }
        client.post(url).json(&body).timeout(timeout)
    } else {
        client.get(url).timeout(timeout)
    };
    request = request.header("X-Token", token);
    let response = request.send().map_err(|error| {
        let code = if error.is_timeout() {
            "timeout"
        } else if error.is_connect() {
            "refused"
        } else {
            "transport"
        };
        rpc_error(code, &error.to_string(), code_retryable(code))
    })?;
    let status = response.status();
    let bytes = response
        .bytes()
        .map_err(|error| rpc_error("transport", &error.to_string(), false))?;
    if bytes.len() > endpoint.max_bytes {
        return Err(rpc_error(
            "invalid_response",
            &format!("sidecar response exceeds {} bytes", endpoint.max_bytes),
            false,
        ));
    }
    if !status.is_success() {
        let text = String::from_utf8_lossy(&bytes);
        let body = serde_json::from_slice::<Value>(&bytes).ok();
        let code = body
            .as_ref()
            .and_then(|value| value.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("upstream_error");
        let message = body
            .as_ref()
            .and_then(|value| value.get("message"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| text.chars().take(300).collect());
        return Err(rpc_error(code, &message, code_retryable(code)));
    }
    serde_json::from_slice(&bytes).map_err(|error| {
        rpc_error(
            "invalid_response",
            &format!("sidecar JSON: {error}"),
            false,
        )
    })
}

pub struct ProxyResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

pub fn proxy(
    app: &AppHandle,
    plugin_id: &str,
    method: &str,
    path: &str,
    body: Option<Vec<u8>>,
) -> Result<ProxyResponse, String> {
    if !path.starts_with('/') || path.contains("..") {
        return Err("unsafe sidecar proxy path".into());
    }
    let (port, token) = {
        let state = app.state::<SidecarState>();
        let map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
        let sidecar = map
            .get(plugin_id)
            .ok_or_else(|| format!("sidecar is not running: {plugin_id}"))?;
        (sidecar.port, sidecar.token.clone())
    };
    let client = shared_client()?;
    let url = format!("http://127.0.0.1:{port}{path}");
    let timeout = Duration::from_secs(30);
    let mut request = if method.eq_ignore_ascii_case("POST") {
        client.post(url).timeout(timeout)
    } else {
        client.get(url).timeout(timeout)
    };
    request = request.header("X-Token", token);
    if let Some(body) = body {
        request = request
            .header("content-type", "application/json")
            .body(body);
    }
    let response = request.send().map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("sidecar proxy response too large".into());
    }
    Ok(ProxyResponse {
        status,
        content_type,
        body: bytes.to_vec(),
    })
}

pub fn stop(app: &AppHandle, plugin_id: &str) {
    let state = app.state::<SidecarState>();
    let mut sidecars = match state.0.lock() {
        Ok(map) => map,
        Err(_) => return,
    };
    if let Some(mut sidecar) = sidecars.remove(plugin_id) {
        stop_sidecar(&mut sidecar);
    }
}

pub fn stop_all(app: &AppHandle) {
    let state = app.state::<SidecarState>();
    let mut sidecars = match state.0.lock() {
        Ok(map) => map,
        Err(_) => return,
    };
    let keys: Vec<String> = sidecars.keys().cloned().collect();
    for key in keys {
        if let Some(mut sidecar) = sidecars.remove(&key) {
            stop_sidecar(&mut sidecar);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::time::Instant;

    fn endpoint(path: &str) -> SidecarEndpoint {
        SidecarEndpoint {
            id: "test".into(),
            method: "POST".into(),
            path: path.into(),
            timeout_ms: 5_000,
            max_bytes: 1 << 20,
        }
    }

    /// Minimal one-shot HTTP server: returns a fixed response and the raw request.
    fn serve_once(status: &'static str, body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                    let len = head
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        break;
                    }
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            String::from_utf8_lossy(&buf).to_string()
        });
        (port, handle)
    }

    #[test]
    fn rpc_error_is_structured_json() {
        let value: Value = serde_json::from_str(&rpc_error("busy", "slow down", true)).unwrap();
        assert_eq!(value["code"], "busy");
        assert_eq!(value["message"], "slow down");
        assert_eq!(value["retryable"], true);
        assert!(code_retryable("timeout"));
        assert!(!code_retryable("invalid_request"));
    }

    #[test]
    fn path_without_placeholder_keeps_id_in_body() {
        let (port, server) = serve_once("200 OK", r#"{"ok":true}"#);
        let result = call_inner(port, "tok", &endpoint("/api/echo"), json!({"id": "abc", "x": 1}));
        assert!(result.is_ok());
        let request = server.join().unwrap();
        assert!(request.contains("\"id\":\"abc\""), "request: {request}");
    }

    #[test]
    fn path_with_placeholder_replaces_and_drops_body_id() {
        let (port, server) = serve_once("200 OK", r#"{"ok":true}"#);
        let result = call_inner(port, "tok", &endpoint("/api/items/{id}"), json!({"id": "abc", "x": 1}));
        assert!(result.is_ok());
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/items/abc "), "request: {request}");
        assert!(!request.contains("\"id\":\"abc\""), "request: {request}");
    }

    #[test]
    fn sidecar_error_body_maps_to_code() {
        let (port, server) = serve_once(
            "500 Internal Server Error",
            r#"{"error":"busy","message":"too many"}"#,
        );
        let error = call_inner(port, "tok", &endpoint("/api/x"), json!({})).unwrap_err();
        let value: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(value["code"], "busy");
        assert_eq!(value["message"], "too many");
        assert_eq!(value["retryable"], true);
        server.join().ok();
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = match stream.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => n,
                Err(_) => return None,
            };
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                let len = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if buf.len() >= pos + 4 + len {
                    return Some(buf);
                }
            }
        }
    }

    fn serve_delayed(delay: Duration) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            thread::sleep(delay);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
            );
        });
        (port, handle)
    }

    fn serve_keepalive(count: usize, body: &'static str) -> (u16, std::thread::JoinHandle<usize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let mut accepted = 0usize;
            let mut served = 0usize;
            while served < count {
                let (mut stream, _) = listener.accept().unwrap();
                accepted += 1;
                stream
                    .set_read_timeout(Some(Duration::from_millis(500)))
                    .unwrap();
                while served < count {
                    if read_http_request(&mut stream).is_none() {
                        break;
                    }
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    if stream.write_all(response.as_bytes()).is_err() {
                        break;
                    }
                    served += 1;
                }
            }
            accepted
        });
        (port, handle)
    }

    #[test]
    fn shared_client_is_one_process_wide_instance() {
        let first = shared_client().unwrap();
        let second = shared_client().unwrap();
        assert!(
            std::ptr::eq(first, second),
            "all sidecar HTTP calls must share one client"
        );
    }

    #[test]
    fn shared_client_applies_timeout_per_request() {
        let (slow_port, slow) = serve_delayed(Duration::from_millis(600));
        let mut short_timeout = endpoint("/api/slow");
        short_timeout.timeout_ms = 80;
        let error = call_inner(slow_port, "tok", &short_timeout, json!({})).unwrap_err();
        let value: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(value["code"], "timeout");
        assert_eq!(value["retryable"], true);
        slow.join().ok();

        let (fast_port, fast) = serve_once("200 OK", r#"{"ok":true}"#);
        let mut long_timeout = endpoint("/api/fast");
        long_timeout.timeout_ms = 5_000;
        let result = call_inner(fast_port, "tok", &long_timeout, json!({"id":"a"})).unwrap();
        assert_eq!(result["ok"], true);
        fast.join().unwrap();
    }

    #[test]
    fn shared_client_reuses_one_connection_for_sequential_calls() {
        let (port, server) = serve_keepalive(3, r#"{"ok":true}"#);
        for index in 0..3 {
            let result = call_inner(port, "tok", &endpoint("/api/echo"), json!({"n": index}))
                .unwrap();
            assert_eq!(result["ok"], true);
        }
        let accepted = server.join().unwrap();
        assert_eq!(
            accepted, 1,
            "sequential sidecar calls should reuse the pooled loopback connection"
        );
    }

    #[test]
    fn connection_refused_maps_to_retryable_refused() {
        let port = free_port().unwrap();
        let error = call_inner(port, "tok", &endpoint("/api/x"), json!({})).unwrap_err();
        let value: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(value["code"], "refused");
        assert_eq!(value["retryable"], true);
    }

    #[test]
    fn health_once_uses_shared_client_and_reads_json() {
        let (port, server) = serve_once("200 OK", r#"{"ok":true}"#);
        let value = health_once(port, "tok", "/api/health").unwrap();
        assert_eq!(value["ok"], true);
        let request = server.join().unwrap();
        assert!(
            request.to_ascii_lowercase().contains("x-token: tok"),
            "request: {request}"
        );
    }

    fn write_fake_interpreter(path: &Path) {
        fs::write(path, b"fake interpreter").unwrap();
    }

    fn candidate_programs(candidates: Vec<LaunchCandidate>) -> Vec<PathBuf> {
        candidates
            .into_iter()
            .map(|candidate| candidate.program)
            .collect()
    }

    #[test]
    fn python_sidecar_prefers_same_directory_windowless_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);

        assert_eq!(
            candidate_programs(python_candidates(&console)),
            vec![windowless, console],
            "the windowless runtime must be tried before the console interpreter"
        );
    }

    #[test]
    fn python_sidecar_without_windowless_runtime_uses_console_only() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        write_fake_interpreter(&console);

        assert_eq!(candidate_programs(python_candidates(&console)), vec![console]);
    }

    #[test]
    fn empty_windowless_stub_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        // Microsoft Store / app-execution aliases are zero-byte stubs; they are
        // not real interpreters and must not be preferred.
        fs::write(&windowless, b"").unwrap();

        assert_eq!(candidate_programs(python_candidates(&console)), vec![console]);
    }

    #[test]
    fn explicit_windowless_interpreter_is_kept_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);

        assert_eq!(
            candidate_programs(python_candidates(&windowless)),
            vec![windowless],
            "an explicitly configured pythonw.exe must not be rewritten"
        );
    }

    #[test]
    fn custom_interpreter_is_kept_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        let custom = dir.path().join("portable-python-runtime.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);
        write_fake_interpreter(&custom);

        assert_eq!(
            candidate_programs(python_candidates(&custom)),
            vec![custom],
            "a user-supplied interpreter keeps its exact executable"
        );
    }

    #[test]
    fn versioned_python_interpreter_is_not_guessed() {
        let dir = tempfile::tempdir().unwrap();
        let versioned = dir.path().join("python3.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&versioned);
        write_fake_interpreter(&windowless);

        assert_eq!(
            candidate_programs(python_candidates(&versioned)),
            vec![versioned],
            "only the canonical python.exe gets a pythonw.exe sibling substitution"
        );
    }

    #[test]
    fn bare_python_name_resolves_into_path_directory() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);

        let resolved = resolve_interpreter("python.exe", Some(dir.path().as_os_str()));
        assert_eq!(resolved, console);
        assert_eq!(
            candidate_programs(python_candidates(&resolved)),
            vec![windowless, console]
        );
    }

    #[test]
    fn windows_apps_aliases_and_empty_stubs_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        let alias = root.path().join("WindowsApps");
        let real = root.path().join("Python312");
        fs::create_dir_all(&alias).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::write(alias.join("python.exe"), b"").unwrap();
        fs::write(alias.join("pythonw.exe"), b"").unwrap();
        write_fake_interpreter(&real.join("python.exe"));
        write_fake_interpreter(&real.join("pythonw.exe"));
        let path_env =
            std::env::join_paths([alias.as_os_str(), real.as_os_str()]).unwrap();

        let resolved = resolve_interpreter("python.exe", Some(&path_env));
        assert_eq!(
            resolved,
            real.join("python.exe"),
            "zero-byte app aliases must not shadow a real interpreter"
        );
    }

    #[test]
    fn failed_windowless_launch_falls_back_to_console_and_logs_reason() {
        let dir = tempfile::tempdir().unwrap();
        let host_log = dir.path().join("host-stdio.log");
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);
        let candidates = python_candidates(&console);
        let mut attempted: Vec<PathBuf> = Vec::new();

        let selected = run_candidates(&candidates, &host_log, |candidate| {
            attempted.push(candidate.program.clone());
            if candidate.program == windowless {
                Err("health status 503".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap();

        assert_eq!(selected, 1, "the console interpreter is the accepted fallback");
        assert_eq!(attempted, vec![windowless, console]);
        let logged = fs::read_to_string(&host_log).unwrap();
        assert!(logged.contains("pythonw.exe"), "log: {logged}");
        assert!(logged.contains("health status 503"), "log: {logged}");
        assert!(logged.contains("falling back"), "log: {logged}");
    }

    #[test]
    fn healthy_windowless_launch_does_not_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let host_log = dir.path().join("host-stdio.log");
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);
        let candidates = python_candidates(&console);
        let mut attempted: Vec<PathBuf> = Vec::new();

        let selected = run_candidates(&candidates, &host_log, |candidate| {
            attempted.push(candidate.program.clone());
            Ok(())
        })
        .unwrap();

        assert_eq!(selected, 0);
        assert_eq!(attempted, vec![windowless]);
        let logged = fs::read_to_string(&host_log).unwrap();
        assert!(!logged.contains("falling back"), "log: {logged}");
    }

    #[test]
    fn all_candidates_failing_reports_the_last_error() {
        let dir = tempfile::tempdir().unwrap();
        let host_log = dir.path().join("host-stdio.log");
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);
        let candidates = python_candidates(&console);
        let mut attempted: Vec<PathBuf> = Vec::new();

        let error = run_candidates(&candidates, &host_log, |candidate| {
            attempted.push(candidate.program.clone());
            if candidate.program == windowless {
                Err("windowless spawn failed".to_string())
            } else {
                Err("console health failed".to_string())
            }
        })
        .unwrap_err();

        assert_eq!(error, "console health failed");
        assert_eq!(attempted, vec![windowless, console]);
        let logged = fs::read_to_string(&host_log).unwrap();
        assert!(logged.contains("windowless spawn failed"), "log: {logged}");
        assert!(logged.contains("console health failed"), "log: {logged}");
        assert!(logged.contains("no fallback left"), "log: {logged}");
    }

    #[cfg(windows)]
    #[test]
    fn bare_python_without_exe_resolves_path_console_and_windowless() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);

        let resolved = resolve_interpreter("python", Some(dir.path().as_os_str()));
        assert_eq!(resolved, console);
        assert_eq!(
            candidate_programs(python_candidates(&resolved)),
            vec![windowless, console]
        );
    }

    #[cfg(windows)]
    #[test]
    fn extensionless_python_path_uses_same_directory_windowless() {
        let dir = tempfile::tempdir().unwrap();
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        write_fake_interpreter(&windowless);
        let extensionless = dir.path().join("python");

        let resolved = resolve_interpreter(extensionless.to_str().unwrap(), None);
        assert_eq!(resolved, console);
        assert_eq!(
            candidate_programs(python_candidates(&resolved)),
            vec![windowless.clone(), console]
        );
        assert_eq!(
            candidate_programs(python_candidates(&extensionless)),
            vec![windowless, extensionless],
            "an extensionless python path still finds its pythonw.exe sibling"
        );
    }

    #[test]
    fn missing_windowless_logs_skip_reason_and_uses_console() {
        let dir = tempfile::tempdir().unwrap();
        let host_log = dir.path().join("host-stdio.log");
        let console = dir.path().join("python.exe");
        write_fake_interpreter(&console);

        let candidates = python_candidates_logged(&console, &host_log);

        assert_eq!(candidate_programs(candidates), vec![console]);
        let logged = fs::read_to_string(&host_log).unwrap();
        assert!(
            logged.contains("windowless runtime skipped"),
            "log: {logged}"
        );
        assert!(logged.contains("pythonw.exe"), "log: {logged}");
        assert!(logged.contains("missing"), "log: {logged}");
        assert!(logged.contains("python.exe"), "log: {logged}");
    }

    #[test]
    fn empty_windowless_stub_logs_skip_reason_and_uses_console() {
        let dir = tempfile::tempdir().unwrap();
        let host_log = dir.path().join("host-stdio.log");
        let console = dir.path().join("python.exe");
        let windowless = dir.path().join("pythonw.exe");
        write_fake_interpreter(&console);
        fs::write(&windowless, b"").unwrap();

        let candidates = python_candidates_logged(&console, &host_log);

        assert_eq!(candidate_programs(candidates), vec![console]);
        let logged = fs::read_to_string(&host_log).unwrap();
        assert!(
            logged.contains("windowless runtime skipped"),
            "log: {logged}"
        );
        assert!(logged.contains("pythonw.exe"), "log: {logged}");
        assert!(logged.contains("zero-byte stub"), "log: {logged}");
        assert!(logged.contains("python.exe"), "log: {logged}");
    }

    #[cfg(windows)]
    #[test]
    fn spawn_sidecar_stops_health_loop_when_child_exits_early() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("exit.cmd");
        fs::write(&script, "@set /p line=\r\n@exit /b 3\r\n").unwrap();
        let logs = dir.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        let comspec = std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        let spec = SidecarSpec {
            plugin_id: "early-exit".into(),
            command: comspec,
            args: vec![
                "/d".into(),
                "/c".into(),
                script.to_string_lossy().to_string(),
            ],
            health_path: "/health".into(),
            data_dir: dir.path().join("data"),
            log_file: logs.join("sidecar.log"),
            endpoints: Vec::new(),
            max_in_flight: 1,
        };
        let candidate = LaunchCandidate {
            program: spec.command.clone(),
        };
        let started = Instant::now();
        let error = match spawn_sidecar(&spec, &candidate) {
            Ok(mut sidecar) => {
                stop_sidecar(&mut sidecar);
                panic!("early-exiting child must fail health");
            }
            Err(error) => error,
        };
        let elapsed = started.elapsed();
        assert!(error.contains("exited early"), "error: {error}");
        assert!(
            elapsed < Duration::from_secs(2),
            "early exit must not wait out the full 5s health window: {elapsed:?}"
        );
    }

    #[cfg(windows)]
    fn real_pythonw_for_smoke() -> Option<PathBuf> {
        let preferred = PathBuf::from(
            r"C:\Users\34292\AppData\Local\Programs\Python\Python311\pythonw.exe",
        );
        if is_real_executable(&preferred) {
            return Some(preferred);
        }
        let resolved = resolve_interpreter(
            "python.exe",
            std::env::var_os("PATH").as_deref(),
        );
        python_candidates(&resolved)
            .into_iter()
            .map(|candidate| candidate.program)
            .find(|program| {
                program
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("pythonw.exe"))
                    && is_real_executable(program)
            })
    }

    #[cfg(windows)]
    #[test]
    fn real_pythonw_sidecar_smoke() {
        let Some(pythonw) = real_pythonw_for_smoke() else {
            eprintln!("skipping real pythonw smoke: pythonw.exe not available on this machine");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("smoke_sidecar.py");
        let source = r##"
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread

token = sys.stdin.readline().strip()
if not token:
    sys.exit(2)
port = int(sys.argv[1])

class Handler(BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        pass

    def _send(self, code, body):
        data = body.encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _authorized(self):
        return self.headers.get("X-Token") == token

    def do_GET(self):
        if self.path != "/health":
            self._send(404, '{"ok":false}')
            return
        if not self._authorized():
            self._send(401, '{"ok":false}')
            return
        self._send(200, '{"ok":true}')

    def do_POST(self):
        if self.path != "/shutdown":
            self._send(404, '{"ok":false}')
            return
        if not self._authorized():
            self._send(401, '{"ok":false}')
            return
        self._send(200, '{"ok":true}')
        Thread(target=server.shutdown, daemon=True).start()

server = HTTPServer(("127.0.0.1", port), Handler)

def watch_stdin():
    for line in sys.stdin:
        if line.strip() == "shutdown":
            server.shutdown()
            return

Thread(target=watch_stdin, daemon=True).start()
server.serve_forever()
server.server_close()
"##;
        fs::write(&script, source).unwrap();
        let logs = dir.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        let spec = SidecarSpec {
            plugin_id: "pythonw-smoke".into(),
            command: script,
            args: vec!["${port}".into()],
            health_path: "/health".into(),
            data_dir: dir.path().join("data"),
            log_file: logs.join("sidecar.log"),
            endpoints: vec![SidecarEndpoint {
                id: "shutdown".into(),
                method: "POST".into(),
                path: "/shutdown".into(),
                timeout_ms: 5_000,
                max_bytes: 1 << 20,
            }],
            max_in_flight: 1,
        };
        let candidate = LaunchCandidate {
            program: pythonw.clone(),
        };
        let mut sidecar = spawn_sidecar(&spec, &candidate).unwrap_or_else(|error| {
            let log = fs::read_to_string(logs.join("host-stdio.log")).unwrap_or_default();
            panic!(
                "pythonw sidecar failed via {}: {error}; host log: {log}",
                pythonw.display()
            )
        });
        let health = health_once(sidecar.port, &sidecar.token, "/health")
            .expect("health with the stdin token must succeed under pythonw.exe");
        assert_eq!(health["ok"], true);
        assert!(
            health_once(sidecar.port, "wrong-token", "/health").is_err(),
            "health must reject the wrong X-Token"
        );
        let started = Instant::now();
        stop_sidecar(&mut sidecar);
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(5),
            "stop_sidecar should ask pythonw.exe to exit gracefully: {elapsed:?}"
        );
        assert!(
            matches!(sidecar.child.try_wait(), Ok(Some(_))),
            "pythonw.exe sidecar should have exited after stdin shutdown"
        );
    }
}
