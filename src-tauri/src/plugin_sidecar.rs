use crate::plugin_registry::SidecarEndpoint;
use reqwest::header::CONTENT_TYPE;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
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
    let stdout = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&host_log)
        .map_err(|error| format!("host log open failed: {error}"))?;
    let stderr = stdout
        .try_clone()
        .map_err(|error| format!("host log clone failed: {error}"))?;
    let port = free_port()?;
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python.exe".to_string());
    let is_python = spec
        .command
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("py"));
    let mut command = if is_python {
        let mut command = Command::new(python);
        command.arg(&spec.command);
        command
    } else {
        Command::new(&spec.command)
    };
    // Python is a console program; without CREATE_NO_WINDOW a GUI host pops
    // a terminal window every time the sidecar starts.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);

    command
        .args(build_args(spec, port))
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));

    let mut child = command
        .spawn()
        .map_err(|error| format!("sidecar spawn failed: {error}"))?;
    let job = create_job()?;
    if let Err(error) = assign_job(job, child.id()) {
        let _ = child.kill();
        close_job(job);
        return Err(format!("sidecar job assignment failed: {error}"));
    }

    let token = format!("sidecar-{}-{}", std::process::id(), port);
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(format!("{token}\n").as_bytes())
            .map_err(|error| error.to_string())?;
        stdin.flush().map_err(|error| error.to_string())?;
    } else {
        let _ = child.kill();
        close_job(job);
        return Err("sidecar stdin unavailable".into());
    }

    let mut last = String::new();
    for _ in 0..50 {
        match health_once(port, &token, &spec.health_path) {
            Ok(_) => {
                let state = app.state::<SidecarState>();
                state
                    .0
                    .lock()
                    .map_err(|_| "sidecar state poisoned")?
                    .insert(
                        spec.plugin_id.clone(),
                        Sidecar {
                            child,
                            job,
                            token,
                            port,
                            health_path: spec.health_path.clone(),
                            endpoints: spec.endpoints.clone(),
                            max_in_flight: spec.max_in_flight,
                        },
                    );
                return Ok(());
            }
            Err(error) => {
                last = error;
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
}
