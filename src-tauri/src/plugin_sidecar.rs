use crate::plugin_registry::SidecarEndpoint;
use reqwest::header::CONTENT_TYPE;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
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
}

pub(crate) struct Sidecar {
    child: Child,
    job: usize,
    token: String,
    port: u16,
    health_path: String,
    endpoints: Vec<SidecarEndpoint>,
}

#[derive(Default)]
pub struct SidecarState(pub(crate) Mutex<HashMap<String, Sidecar>>);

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

fn health_once(port: u16, token: &str, path: &str) -> Result<Value, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(700))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(format!("http://127.0.0.1:{port}{path}"))
        .header("X-Token", token)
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

fn start(app: &AppHandle, spec: &SidecarSpec) -> Result<(), String> {
    if !spec.command.is_file() {
        return Err(format!("sidecar command missing: {}", spec.command.display()));
    }
    fs::create_dir_all(&spec.data_dir).map_err(|error| error.to_string())?;
    if let Some(parent) = spec.log_file.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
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
        .stdout(Stdio::null())
        .stderr(Stdio::null());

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
    if should_start {
        start(app, spec)
    } else {
        Ok(())
    }
}

pub fn status(app: &AppHandle, plugin_id: &str) -> Result<Value, String> {
    let state = app.state::<SidecarState>();
    let mut map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
    match map.get_mut(plugin_id) {
        Some(sidecar) => match sidecar.child.try_wait() {
            Ok(None) => Ok(json!({
                "running": true,
                "plugin_id": plugin_id,
                "pid": sidecar.child.id(),
                "port": sidecar.port,
            })),
            _ => Ok(json!({ "running": false, "plugin_id": plugin_id })),
        },
        None => Ok(json!({ "running": false, "plugin_id": plugin_id })),
    }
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
    let (port, token, endpoint) = {
        let state = app.state::<SidecarState>();
        let map = state.0.lock().map_err(|_| "sidecar state poisoned")?;
        let sidecar = map
            .get(plugin_id)
            .ok_or_else(|| format!("sidecar is not running: {plugin_id}"))?;
        let endpoint = sidecar
            .endpoints
            .iter()
            .find(|endpoint| endpoint.id == endpoint_id)
            .cloned()
            .ok_or_else(|| format!("endpoint not allowed: {endpoint_id}"))?;
        (sidecar.port, sidecar.token.clone(), endpoint)
    };

    let mut path = endpoint.path.clone();
    if let Some(id) = params.get("id").and_then(Value::as_str) {
        if !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
            return Err("invalid endpoint id parameter".into());
        }
        path = path.replace("{id}", id);
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(endpoint.timeout_ms))
        .build()
        .map_err(|error| error.to_string())?;
    let url = format!("http://127.0.0.1:{port}{path}");
    let mut request = if endpoint.method == "POST" {
        let mut body = params.clone();
        if let Some(object) = body.as_object_mut() {
            object.remove("id");
        }
        client.post(url).json(&body)
    } else {
        client.get(url)
    };
    request = request.header("X-Token", token);
    let response = request.send().map_err(|error| error.to_string())?;
    let status = response.status();
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() > endpoint.max_bytes {
        return Err(format!("sidecar response exceeds {} bytes", endpoint.max_bytes));
    }
    if !status.is_success() {
        let text = String::from_utf8_lossy(&bytes);
        return Err(format!("sidecar HTTP {status}: {}", text.chars().take(300).collect::<String>()));
    }
    serde_json::from_slice(&bytes).map_err(|error| format!("sidecar JSON: {error}"))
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
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let url = format!("http://127.0.0.1:{port}{path}");
    let mut request = if method.eq_ignore_ascii_case("POST") {
        client.post(url)
    } else {
        client.get(url)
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
