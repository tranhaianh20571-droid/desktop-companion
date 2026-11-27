use serde_json::{json, Value};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mode = arg_value(&args, "--mode").unwrap_or_else(|| "job".to_string());
    let report = arg_value(&args, "--report")
        .map(PathBuf::from)
        .unwrap_or_else(default_report);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let stub = root.join("stub_sidecar.py");
    let pid_file = root.join(format!("child-{}.pid", std::process::id()));
    let log_file = root.join("stub-sidecar.log");

    let job = create_kill_job()?;
    match mode.as_str() {
        "job" => run_job(&job, &stub, &pid_file, &log_file, &report)?,
        "graceful" => run_graceful(&job, &stub, &pid_file, &log_file, &report)?,
        "restart" => run_restart(&job, &stub, &pid_file, &log_file, &report)?,
        other => return Err(format!("unknown mode: {other}").into()),
    }
    #[cfg(windows)]
    unsafe {
        let _ = CloseHandle(job);
    }
    Ok(())
}

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).cloned()
}

fn default_report() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar-report.json")
}

fn spawn_stub(
    stub: &Path,
    pid_file: &Path,
    log_file: &Path,
    exit_after: Option<u32>,
) -> Result<Child, Box<dyn Error>> {
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python.exe".to_string());
    let mut command = Command::new(python);
    command
        .arg(stub)
        .arg("--pid-file")
        .arg(pid_file)
        .arg("--log-file")
        .arg(log_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(seconds) = exit_after {
        command.arg("--exit-after").arg(seconds.to_string());
    }
    Ok(command.spawn()?)
}

fn write_report(path: &Path, value: &Value) -> Result<(), Box<dyn Error>> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn run_job(
    job: &JobHandle,
    stub: &Path,
    pid_file: &Path,
    log_file: &Path,
    report: &Path,
) -> Result<(), Box<dyn Error>> {
    let child = spawn_stub(stub, pid_file, log_file, None)?;
    let pid = child.id();
    assign_job(job, pid)?;
    write_report(
        report,
        &json!({
            "mode": "job",
            "host_pid": std::process::id(),
            "child_pid": pid,
            "job": "kill-on-close",
        }),
    )?;
    // The test harness kills this host. The OS closes the job handle and
    // terminates the assigned child if KILL_ON_JOB_CLOSE works.
    thread::sleep(Duration::from_secs(300));
    let _ = child;
    Ok(())
}

fn run_graceful(
    job: &JobHandle,
    stub: &Path,
    pid_file: &Path,
    log_file: &Path,
    report: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut child = spawn_stub(stub, pid_file, log_file, None)?;
    let pid = child.id();
    assign_job(job, pid)?;
    write_report(
        report,
        &json!({
            "mode": "graceful",
            "host_pid": std::process::id(),
            "child_pid": pid,
            "phase": "started",
        }),
    )?;
    thread::sleep(Duration::from_secs(2));
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(b"shutdown\n")?;
        stdin.flush()?;
    }
    let status = child.wait()?;
    write_report(
        report,
        &json!({
            "mode": "graceful",
            "host_pid": std::process::id(),
            "child_pid": pid,
            "exit_code": status.code(),
            "phase": "stopped",
        }),
    )?;
    Ok(())
}

fn run_restart(
    job: &JobHandle,
    stub: &Path,
    pid_file: &Path,
    log_file: &Path,
    report: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut attempts = Vec::new();
    for attempt in 1..=3 {
        let mut child = spawn_stub(stub, pid_file, log_file, Some(1))?;
        let pid = child.id();
        assign_job(job, pid)?;
        let status = child.wait()?;
        attempts.push(json!({
            "attempt": attempt,
            "pid": pid,
            "exit_code": status.code(),
        }));
        thread::sleep(Duration::from_secs(1));
    }
    write_report(
        report,
        &json!({
            "mode": "restart",
            "host_pid": std::process::id(),
            "attempts": attempts,
        }),
    )?;
    Ok(())
}

#[cfg(windows)]
type JobHandle = HANDLE;

#[cfg(not(windows))]
type JobHandle = ();

#[cfg(windows)]
fn create_kill_job() -> Result<JobHandle, Box<dyn Error>> {
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )?;
        Ok(job)
    }
}

#[cfg(not(windows))]
fn create_kill_job() -> Result<JobHandle, Box<dyn Error>> {
    Err("job object spike requires Windows".into())
}

#[cfg(windows)]
fn assign_job(job: &JobHandle, pid: u32) -> Result<(), Box<dyn Error>> {
    unsafe {
        let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid)?;
        AssignProcessToJobObject(*job, process)?;
        let _ = CloseHandle(process);
        Ok(())
    }
}

#[cfg(not(windows))]
fn assign_job(_job: &JobHandle, _pid: u32) -> Result<(), Box<dyn Error>> {
    Err("job object spike requires Windows".into())
}
