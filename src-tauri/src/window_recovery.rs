// 透明窗口与 WebView2 故障恢复、DWM 重建恢复、单实例互斥与崩溃日志。
// 宿主侧原生防线：避免渲染进程 OOM / DWM 重启 / 重复启动留下不可恢复的空白块或僵尸进程。

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::plugin_host;

/// 单窗口 60 秒内最多自动恢复 5 次；超过则认定为崩溃循环，停止无休止重载。
const CRASH_WINDOW: Duration = Duration::from_secs(60);
const MAX_RECOVERIES_IN_WINDOW: usize = 5;
const RECOVER_BACKOFF_MS: [u64; MAX_RECOVERIES_IN_WINDOW] = [400, 1_000, 2_000, 4_000, 4_000];

/// WebView2 共享浏览器进程退出时，5 分钟内最多自动重启宿主 2 次。
const RELAUNCH_WINDOW_SECS: u64 = 300;
const MAX_RELAUNCHES_IN_WINDOW: usize = 2;

#[derive(Default)]
struct CrashLimiter {
    history: HashMap<String, VecDeque<Instant>>,
}

impl CrashLimiter {
    fn record(&mut self, label: &str, now: Instant) -> Option<Duration> {
        let entries = self.history.entry(label.to_string()).or_default();
        while let Some(&front) = entries.front() {
            if now.saturating_duration_since(front) > CRASH_WINDOW {
                entries.pop_front();
            } else {
                break;
            }
        }
        if entries.len() >= MAX_RECOVERIES_IN_WINDOW {
            return None;
        }
        entries.push_back(now);
        let delay_ms = RECOVER_BACKOFF_MS[(entries.len() - 1).min(RECOVER_BACKOFF_MS.len() - 1)];
        Some(Duration::from_millis(delay_ms))
    }

    fn forget(&mut self, label: &str) {
        self.history.remove(label);
    }
}

fn crash_limiter() -> &'static Mutex<CrashLimiter> {
    static LIMITER: OnceLock<Mutex<CrashLimiter>> = OnceLock::new();
    LIMITER.get_or_init(|| Mutex::new(CrashLimiter::default()))
}

pub fn forget(label: &str) {
    if let Ok(mut limiter) = crash_limiter().lock() {
        limiter.forget(label);
    }
}

/// 过滤并记录重启时间戳，返回是否仍允许本次自动重启，以及应当回写的时间戳列表。
fn evaluate_relaunch_budget(existing: &[u64], now_secs: u64) -> (bool, Vec<u64>) {
    let mut recent: Vec<u64> = existing
        .iter()
        .copied()
        .filter(|&ts| ts <= now_secs && now_secs - ts <= RELAUNCH_WINDOW_SECS)
        .collect();
    if recent.len() >= MAX_RELAUNCHES_IN_WINDOW {
        return (false, recent);
    }
    recent.push(now_secs);
    (true, recent)
}

fn parse_timestamps(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| line.trim().parse::<u64>().ok())
        .collect()
}

fn consume_relaunch_budget(app: &AppHandle) -> bool {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let Ok(dir) = app.path().app_local_data_dir() else {
        return false;
    };
    let path = dir.join("relaunch-history.txt");
    let existing = fs::read_to_string(&path)
        .map(|text| parse_timestamps(&text))
        .unwrap_or_default();
    let (allowed, recent) = evaluate_relaunch_budget(&existing, now_secs);
    let body = recent
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(&path, body);
    allowed
}

/// 把 panic 记入 `%LOCALAPPDATA%\com.desktopcompanion.pet\plugin-window.log`，
/// 避免 `windows_subsystem = "windows"` 下无 stderr 导致崩溃无痕迹。
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let dir = PathBuf::from(local_app_data).join("com.desktopcompanion.pet");
            let _ = fs::create_dir_all(&dir);
            let path = dir.join("plugin-window.log");
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let thread = std::thread::current();
                let thread_name = thread.name().unwrap_or("unnamed");
                let location = info
                    .location()
                    .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
                    .unwrap_or_else(|| "unknown".into());
                let payload = if let Some(msg) = info.payload().downcast_ref::<&str>() {
                    (*msg).to_string()
                } else if let Some(msg) = info.payload().downcast_ref::<String>() {
                    msg.clone()
                } else {
                    "non-string panic payload".into()
                };
                let _ = writeln!(
                    file,
                    "{} PANIC thread={} at={} msg={}",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    thread_name,
                    location,
                    payload
                );
            }
        }
        previous(info);
    }));
}

#[derive(Clone, Copy, Debug)]
pub struct WindowProfile {
    pub is_pet: bool,
    pub transparent: bool,
    pub is_edge: bool,
}

pub fn attach_pet(window: &WebviewWindow) {
    attach_window(
        window,
        WindowProfile {
            is_pet: true,
            transparent: true,
            is_edge: false,
        },
    );
}

pub fn attach_plugin(window: &WebviewWindow, transparent: bool, is_edge: bool) {
    attach_window(
        window,
        WindowProfile {
            is_pet: false,
            transparent,
            is_edge,
        },
    );
}

pub fn attach_plain(window: &WebviewWindow) {
    attach_window(
        window,
        WindowProfile {
            is_pet: false,
            transparent: false,
            is_edge: false,
        },
    );
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
    };
    use webview2_com::ProcessFailedEventHandler;
    use windows::core::w;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND,
    };
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, InvalidateRect};
    use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, PostMessageW, RegisterWindowMessageW, SetWindowPos, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_DWMCOMPOSITIONCHANGED,
        WM_NCDESTROY,
    };

    const SUBCLASS_ID: usize = 0xDC01_0001;
    static BROWSER_RECOVERY_STARTED: AtomicBool = AtomicBool::new(false);

    fn instance_mutex_slot() -> &'static Mutex<Option<isize>> {
        static SLOT: OnceLock<Mutex<Option<isize>>> = OnceLock::new();
        SLOT.get_or_init(|| Mutex::new(None))
    }

    fn activate_message() -> u32 {
        static MSG: OnceLock<u32> = OnceLock::new();
        *MSG.get_or_init(|| unsafe {
            RegisterWindowMessageW(w!("com.desktopcompanion.pet.activate"))
        })
    }

    /// 占用命名互斥量以防止双开争抢 8765 与 WebView2 profile；
    /// 若已有实例运行，则向其发送唤醒消息并返回 `false`。
    pub fn acquire_single_instance() -> bool {
        if std::env::var("PET_ALLOW_MULTI_INSTANCE").ok().as_deref() == Some("1") {
            return true;
        }
        unsafe {
            let Ok(handle) = CreateMutexW(
                None,
                true,
                w!("Local\\com.desktopcompanion.pet.single-instance"),
            ) else {
                // 无法创建互斥量时宁可继续启动，避免误阻断用户。
                return true;
            };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                notify_existing_instance();
                return false;
            }
            if let Ok(mut slot) = instance_mutex_slot().lock() {
                *slot = Some(handle.0 as isize);
            }
            true
        }
    }

    pub fn release_single_instance() {
        let handle = instance_mutex_slot()
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(raw) = handle {
            unsafe {
                let h = HANDLE(raw as *mut _);
                let _ = ReleaseMutex(h);
                let _ = CloseHandle(h);
            }
        }
    }

    fn notify_existing_instance() {
        let msg = activate_message();
        if msg == 0 {
            return;
        }
        unsafe {
            if let Ok(hwnd) = FindWindowW(None, w!("桌面伙伴")) {
                if !hwnd.0.is_null() {
                    let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    /// 与 `tao` 创建透明窗时完全一致的 `DwmEnableBlurBehindWindow` 调用：
    /// DWM 崩溃重启（`WM_DWMCOMPOSITIONCHANGED`）或 GPU 进程重启后重申一次，防止透明窗退化成实心白/黑块。
    pub fn reapply_transparent_blur(hwnd: HWND) {
        unsafe {
            let region = CreateRectRgn(0, 0, -1, -1);
            let bb = DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                fEnable: true.into(),
                hRgnBlur: region,
                fTransitionOnMaximized: false.into(),
            };
            let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
            let _ = DeleteObject(region.into());
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }

    struct SubclassContext {
        app: AppHandle,
        label: String,
        profile: WindowProfile,
        activate_msg: u32,
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        uidsubclass: usize,
        dwrefdata: usize,
    ) -> LRESULT {
        if dwrefdata == 0 {
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        let ctx = &*(dwrefdata as *const SubclassContext);
        if msg == WM_DWMCOMPOSITIONCHANGED && ctx.profile.transparent {
            reapply_transparent_blur(hwnd);
            plugin_host::log_window(
                &ctx.app,
                &format!(
                    "dwm composition changed on {}, reapplied blur-behind",
                    ctx.label
                ),
            );
            let app = ctx.app.clone();
            let label = ctx.label.clone();
            let is_pet = ctx.profile.is_pet;
            let is_edge = ctx.profile.is_edge;
            let _ = ctx.app.run_on_main_thread(move || {
                if let Some(window) = app.get_webview_window(&label) {
                    if is_pet || is_edge {
                        if let Ok(dpi) = window.scale_factor() {
                            crate::raster_probe::apply(&window, dpi);
                        }
                    }
                }
            });
        } else if ctx.profile.is_pet && ctx.activate_msg != 0 && msg == ctx.activate_msg {
            plugin_host::log_window(&ctx.app, "second instance requested pet activation");
            let app = ctx.app.clone();
            let _ = ctx.app.run_on_main_thread(move || {
                if let Some(pet) = app.get_webview_window("pet") {
                    if let Ok(hwnd) = pet.hwnd() {
                        reapply_transparent_blur(hwnd);
                    }
                    let _ = pet.unminimize();
                    let _ = pet.show();
                }
            });
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), uidsubclass);
            drop(Box::from_raw(dwrefdata as *mut SubclassContext));
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    fn install_subclass(window: &WebviewWindow, profile: WindowProfile) {
        if !profile.transparent && !profile.is_pet {
            return;
        }
        let app = window.app_handle().clone();
        let label = window.label().to_string();
        let target = window.clone();
        let _ = window.app_handle().run_on_main_thread(move || {
            let Ok(hwnd) = target.hwnd() else {
                return;
            };
            let ctx = Box::new(SubclassContext {
                app,
                label,
                profile,
                activate_msg: activate_message(),
            });
            let ptr = Box::into_raw(ctx) as usize;
            let installed = unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, ptr) };
            if !installed.as_bool() {
                unsafe {
                    drop(Box::from_raw(ptr as *mut SubclassContext));
                }
            }
        });
    }

    fn kind_label(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> &'static str {
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "browser_process_exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "render_process_exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
                "render_process_unresponsive"
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => {
                "frame_render_process_exited"
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED => "utility_process_exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED => {
                "sandbox_helper_process_exited"
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "gpu_process_exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED => {
                "ppapi_plugin_process_exited"
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED => {
                "ppapi_broker_process_exited"
            }
            _ => "unknown_process_exited",
        }
    }

    fn handle_process_failed(
        app: &AppHandle,
        label: &str,
        profile: WindowProfile,
        kind: COREWEBVIEW2_PROCESS_FAILED_KIND,
    ) {
        let kind_name = kind_label(kind);
        plugin_host::log_window(
            app,
            &format!("webview process failed on {label}: {kind_name}"),
        );

        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            if BROWSER_RECOVERY_STARTED.swap(true, Ordering::AcqRel) {
                return;
            }
            let app_clone = app.clone();
            let _ = std::thread::Builder::new()
                .name("browser-crash-recovery".into())
                .spawn(move || recover_browser_exit(app_clone));
            return;
        }

        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED {
            if !profile.transparent {
                return;
            }
            let app_clone = app.clone();
            let label_owned = label.to_string();
            let _ = std::thread::Builder::new()
                .name("gpu-recovery".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    let main_app = app_clone.clone();
                    let _ = app_clone.run_on_main_thread(move || {
                        if let Some(window) = main_app.get_webview_window(&label_owned) {
                            if let Ok(hwnd) = window.hwnd() {
                                reapply_transparent_blur(hwnd);
                            }
                            if profile.is_pet || profile.is_edge {
                                if let Ok(dpi) = window.scale_factor() {
                                    crate::raster_probe::apply(&window, dpi);
                                }
                            }
                        }
                    });
                });
            return;
        }

        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
            || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
        {
            if profile.is_edge {
                crate::edge_window::reset_to_click_through(app, label);
            }
            let delay = crash_limiter()
                .lock()
                .ok()
                .and_then(|mut limiter| limiter.record(label, Instant::now()));
            let Some(delay) = delay else {
                plugin_host::log_window(
                    app,
                    &format!("window {label} hit crash loop ({kind_name}); stopping auto-reload"),
                );
                if profile.transparent && !profile.is_pet {
                    let app_clone = app.clone();
                    let label_owned = label.to_string();
                    let _ = app.run_on_main_thread(move || {
                        if let Some(window) = app_clone.get_webview_window(&label_owned) {
                            let _ = window.hide();
                        }
                    });
                }
                return;
            };

            let app_clone = app.clone();
            let label_owned = label.to_string();
            let _ = std::thread::Builder::new()
                .name("webview-render-recovery".into())
                .spawn(move || {
                    std::thread::sleep(delay);
                    let main_app = app_clone.clone();
                    let _ = app_clone.run_on_main_thread(move || {
                        let Some(window) = main_app.get_webview_window(&label_owned) else {
                            return;
                        };
                        if profile.transparent {
                            if let Ok(hwnd) = window.hwnd() {
                                reapply_transparent_blur(hwnd);
                            }
                        }
                        match window.reload() {
                            Ok(()) => {
                                let _ = window.set_zoom(1.0);
                                if profile.is_pet || profile.is_edge {
                                    if let Ok(dpi) = window.scale_factor() {
                                        crate::raster_probe::apply(&window, dpi);
                                    }
                                }
                                plugin_host::log_window(
                                    &main_app,
                                    &format!(
                                        "recovered {label_owned} after {kind_name} (delay={}ms)",
                                        delay.as_millis()
                                    ),
                                );
                            }
                            Err(error) => {
                                plugin_host::log_window(
                                    &main_app,
                                    &format!(
                                        "reload failed on {label_owned} after {kind_name}: {error}"
                                    ),
                                );
                            }
                        }
                    });
                });
        }
    }

    fn recover_browser_exit(app: AppHandle) {
        crate::plugin_sidecar::stop_all(&app);
        release_single_instance();
        if std::env::var("PET_DISABLE_AUTO_RELAUNCH").ok().as_deref() == Some("1") {
            plugin_host::log_window(
                &app,
                "browser_process_exited: auto-relaunch disabled, exiting cleanly",
            );
            app.exit(1);
            return;
        }
        if !consume_relaunch_budget(&app) {
            plugin_host::log_window(
                &app,
                "browser_process_exited: relaunch budget exhausted, exiting cleanly",
            );
            app.exit(1);
            return;
        }
        match std::env::current_exe() {
            Ok(exe) => match std::process::Command::new(&exe).spawn() {
                Ok(_) => {
                    plugin_host::log_window(
                        &app,
                        "browser_process_exited: spawned replacement host, exiting old instance",
                    );
                    app.exit(0);
                }
                Err(error) => {
                    plugin_host::log_window(
                        &app,
                        &format!("browser_process_exited: relaunch failed: {error}"),
                    );
                    app.exit(1);
                }
            },
            Err(error) => {
                plugin_host::log_window(
                    &app,
                    &format!("browser_process_exited: current_exe failed: {error}"),
                );
                app.exit(1);
            }
        }
    }

    pub fn attach_window(window: &WebviewWindow, profile: WindowProfile) {
        install_subclass(window, profile);
        let app = window.app_handle().clone();
        let label = window.label().to_string();
        let _ = window.with_webview(move |webview| {
            let result: windows::core::Result<()> = (|| unsafe {
                let core = webview.controller().CoreWebView2()?;
                let handler_app = app.clone();
                let handler_label = label.clone();
                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(9);
                    if let Some(args) = args {
                        let _ = args.ProcessFailedKind(&mut kind);
                    }
                    handle_process_failed(&handler_app, &handler_label, profile, kind);
                    Ok(())
                }));
                let mut token: i64 = 0;
                core.add_ProcessFailed(&handler, &mut token)
            })();
            if let Err(error) = result {
                plugin_host::log_window(
                    &app,
                    &format!("failed to attach ProcessFailed handler on {label}: {error}"),
                );
            }
        });
    }
}

#[cfg(windows)]
pub use win::{acquire_single_instance, attach_window, release_single_instance};

#[cfg(not(windows))]
pub fn acquire_single_instance() -> bool {
    true
}

#[cfg(not(windows))]
pub fn release_single_instance() {}

#[cfg(not(windows))]
pub fn attach_window(_window: &WebviewWindow, _profile: WindowProfile) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_limiter_backs_off_then_stops_crash_loop() {
        let mut limiter = CrashLimiter::default();
        let t0 = Instant::now();
        let expected = [400, 1_000, 2_000, 4_000, 4_000];
        for (idx, ms) in expected.iter().enumerate() {
            let delay = limiter.record("pet", t0 + Duration::from_secs(idx as u64));
            assert_eq!(delay, Some(Duration::from_millis(*ms)));
        }
        // 第 6 次仍在 60 秒窗口内：停止自动重载。
        assert_eq!(limiter.record("pet", t0 + Duration::from_secs(10)), None);
        // 另一个窗口独立计数。
        assert_eq!(
            limiter.record("plugin-a-vine", t0 + Duration::from_secs(10)),
            Some(Duration::from_millis(400))
        );
        // 超过 60 秒后滑出窗口，恢复额度。
        assert_eq!(
            limiter.record("pet", t0 + Duration::from_secs(70)),
            Some(Duration::from_millis(400))
        );
    }

    #[test]
    fn crash_limiter_forget_resets_label() {
        let mut limiter = CrashLimiter::default();
        let t0 = Instant::now();
        for _ in 0..MAX_RECOVERIES_IN_WINDOW {
            assert!(limiter.record("plugin-x-popup", t0).is_some());
        }
        assert_eq!(limiter.record("plugin-x-popup", t0), None);
        limiter.forget("plugin-x-popup");
        assert_eq!(
            limiter.record("plugin-x-popup", t0),
            Some(Duration::from_millis(400))
        );
    }

    #[test]
    fn relaunch_budget_caps_within_five_minutes_and_expires_old_entries() {
        let (ok1, h1) = evaluate_relaunch_budget(&[], 1_000);
        assert!(ok1);
        assert_eq!(h1, vec![1_000]);

        let (ok2, h2) = evaluate_relaunch_budget(&h1, 1_100);
        assert!(ok2);
        assert_eq!(h2, vec![1_000, 1_100]);

        // 5 分钟内第 3 次被拦住。
        let (ok3, h3) = evaluate_relaunch_budget(&h2, 1_200);
        assert!(!ok3);
        assert_eq!(h3, vec![1_000, 1_100]);

        // 超过 300 秒后旧记录过期，可以再次重启。
        let (ok4, h4) = evaluate_relaunch_budget(&h3, 1_350);
        assert!(ok4);
        assert_eq!(h4, vec![1_100, 1_350]);
    }
}
