use crate::plugin_menu::{MenuVisibilityState, MENU_CHANGED_EVENT};
use crate::plugin_registry::{self, PluginView};
use crate::plugin_sidecar::{self, SidecarSpec};
use crate::surface::PetSurfaceState;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

pub struct Session {
    token: String,
    plugin_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActivationSource {
    Menu,
    Settings,
    WindowOpen,
}

impl ActivationSource {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "menu" => Ok(Self::Menu),
            "settings" => Ok(Self::Settings),
            "window.open" => Ok(Self::WindowOpen),
            _ => Err("activation source must be menu, settings or window.open".into()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::Settings => "settings",
            Self::WindowOpen => "window.open",
        }
    }
}

fn command_activation(source: Option<&str>) -> Result<Option<ActivationSource>, String> {
    source.map(ActivationSource::parse).transpose()
}

fn activation_script(source: ActivationSource) -> Result<String, String> {
    let detail = serde_json::to_string(&json!({ "source": source.as_str() }))
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "window.dispatchEvent(new CustomEvent(\"pluginactivate\",{{detail:{detail}}}))"
    ))
}

fn dispatch_activation(window: &WebviewWindow, source: ActivationSource) {
    match activation_script(source) {
        Ok(script) => {
            if let Err(error) = window.eval(&script) {
                log_window(
                    window.app_handle(),
                    &format!(
                        "window {} could not receive pluginactivate: {error}",
                        window.label()
                    ),
                );
            }
        }
        Err(error) => log_window(
            window.app_handle(),
            &format!("could not build pluginactivate event: {error}"),
        ),
    }
}

/// Plugin package documents get this policy. `connect-src` must include
/// `http://ipc.localhost`: that is the origin Windows WebView2 uses for
/// `__TAURI_INTERNALS__.invoke`, the only way a plugin page reaches the host.
const PLUGIN_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: asset: http://asset.localhost; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'";

#[derive(Default)]
pub struct PluginState(pub Mutex<HashMap<String, Session>>);

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{:02x}", byte)).collect()
}

fn plugin_hash(plugin_id: &str) -> String {
    let digest = Sha256::digest(plugin_id.as_bytes());
    hex(digest.as_slice())[..12].to_string()
}

fn new_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    let counter = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let digest = Sha256::digest(format!("{}:{}:{}", nanos, std::process::id(), counter).as_bytes());
    hex(digest.as_slice())
}

fn report_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../nh-tmp")
        .join(name)
}

struct PopupPlacement {
    x: i32,
    y: i32,
    height: f64,
}

fn clamp_popup_axis(origin: i64, size: u32, area_origin: i32, area_size: u32) -> i32 {
    let low = i64::from(area_origin);
    let high = low + i64::from(area_size.saturating_sub(size));
    origin
        .clamp(low, high)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

fn popup_placement(app: &AppHandle, width: f64, height: f64) -> Result<PopupPlacement, String> {
    let pet = app
        .get_webview_window("pet")
        .ok_or_else(|| "pet window is unavailable".to_string())?;
    let scale = pet.scale_factor().map_err(|error| error.to_string())?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err("invalid pet scale factor".into());
    }
    // Anchor to the compact pet, not the current (possibly expanded) surface.
    // This keeps the popup on the whale while the menu/settings/panel is open.
    let compact = app
        .state::<PetSurfaceState>()
        .0
        .lock()
        .ok()
        .and_then(|state| state.compact);
    let (pet_x, pet_y, pet_width, pet_height) = if let Some(bounds) = compact {
        (bounds.x, bounds.y, bounds.width, bounds.height)
    } else {
        let position = pet.outer_position().map_err(|error| error.to_string())?;
        let size = pet.outer_size().map_err(|error| error.to_string())?;
        (position.x, position.y, size.width, size.height)
    };
    let popup_width = (width * scale).round().max(1.0) as u32;
    let requested_height = (height * scale).round().max(1.0) as u32;
    let monitor = pet
        .monitor_from_point(
            f64::from(pet_x) + f64::from(pet_width) / 2.0,
            f64::from(pet_y) + f64::from(pet_height) / 2.0,
        )
        .map_err(|error| error.to_string())?
        .or(pet.current_monitor().map_err(|error| error.to_string())?)
        .or(pet.primary_monitor().map_err(|error| error.to_string())?)
        .ok_or_else(|| "no monitor available for popup".to_string())?;
    let area = monitor.work_area();
    let area_x = area.position.x;
    let area_y = area.position.y;
    let area_width = area.size.width;
    let area_height = area.size.height;
    let overlap = (8.0 * scale).round() as i32;
    let x = clamp_popup_axis(
        i64::from(pet_x) + i64::from(pet_width) - i64::from(popup_width),
        popup_width,
        area_x,
        area_width,
    );
    // The popup always sits above the pet. When the pet is close to the top of
    // the work area, shrink the window instead of flipping it below the pet.
    let min_height = (260.0 * scale).round().max(1.0) as u32;
    let available_above = (i64::from(pet_y) - i64::from(area_y) + i64::from(overlap))
        .max(1)
        .min(i64::from(u32::MAX)) as u32;
    let popup_height = requested_height
        .min(available_above)
        .max(min_height)
        .min(area_height)
        .max(1);
    let y_origin = i64::from(pet_y) - i64::from(popup_height) + i64::from(overlap);
    let y = clamp_popup_axis(y_origin, popup_height, area_y, area_height);
    Ok(PopupPlacement {
        x,
        y,
        height: f64::from(popup_height) / scale,
    })
}

fn popup_sizes() -> &'static Mutex<HashMap<String, (f64, f64)>> {
    static SIZES: OnceLock<Mutex<HashMap<String, (f64, f64)>>> = OnceLock::new();
    SIZES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_popup_size(label: &str, width: f64, height: f64) {
    if let Ok(mut sizes) = popup_sizes().lock() {
        sizes.insert(label.to_string(), (width, height));
    }
}

/// Keep open popups attached to the compact pet while it is dragged or moved.
/// The compact anchor (not the expanded surface) is used so opening the pet
/// menu does not throw the popup to another part of the screen.
pub fn reposition_popups(app: &AppHandle) {
    let popups: Vec<(String, WebviewWindow)> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("plugin-") && label.ends_with("-popup"))
        .collect();
    for (label, popup) in popups {
        let Some((width, height)) = popup_sizes()
            .lock()
            .ok()
            .and_then(|sizes| sizes.get(&label).copied())
        else {
            continue;
        };
        let Ok(place) = popup_placement(app, width, height) else {
            continue;
        };
        let scale = popup.scale_factor().unwrap_or(1.0);
        if let Ok(current) = popup.inner_size() {
            let current_height = f64::from(current.height) / scale.max(0.01);
            if (current_height - place.height).abs() > 1.0 {
                let _ = popup.set_size(tauri::LogicalSize::new(width, place.height));
            }
        }
        let _ = popup.set_position(PhysicalPosition::new(place.x, place.y));
    }
}

fn sidecar_spec(
    app: &AppHandle,
    plugin: &plugin_registry::InstalledPlugin,
) -> Result<Option<SidecarSpec>, String> {
    let Some(sidecar) = &plugin.manifest.sidecar else {
        return Ok(None);
    };
    let base = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?
        .join("plugins")
        .join(&plugin.manifest.id);
    Ok(Some(SidecarSpec {
        plugin_id: plugin.manifest.id.clone(),
        command: plugin.root.join(&sidecar.command),
        args: sidecar.args.clone(),
        health_path: sidecar.health.path.clone(),
        data_dir: base.join("data"),
        log_file: base.join("logs").join("sidecar.log"),
        endpoints: sidecar.endpoints.clone(),
        max_in_flight: sidecar.limits.max_in_flight.clamp(1, 8),
    }))
}

pub fn sidecar_persistent(app: &AppHandle, plugin_id: &str) -> bool {
    plugin_registry::resolve(app, plugin_id)
        .ok()
        .map(|plugin| {
            // Persistent lifecycle is a permission granted by the compile-time
            // id list plus a clean file manifest. `source: official` alone is
            // only a label and must not grant auto-start.
            plugin_registry::autostart_permitted(&plugin.manifest.id, &plugin.current.integrity)
                && plugin
                    .manifest
                    .sidecar
                    .as_ref()
                    .map(|sidecar| sidecar.lifecycle == "pet")
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

/// Start what runs without the user opening it: the sidecars declared with
/// `lifecycle: pet` and the windows declared with `autostart`. Runs once at
/// startup, after the plugins are loaded, and again after an install, update or
/// rollback.
///
/// Each plugin's integrity is compared with its file manifest on every run and
/// never cached: a repair or a rollback can put the same package back while the
/// pet is running, and a verdict from earlier in the session no longer holds.
pub fn start_with_pet(app: &AppHandle) {
    // Load first so a crash-recovery rename restores the active version before
    // version cleanup runs.
    let Ok(plugins) = plugin_registry::list(app) else {
        return;
    };
    for plugin in plugins {
        let id = &plugin.manifest.id;
        let pet_sidecar = plugin_registry::official_id_allowed(id)
            && plugin
                .manifest
                .sidecar
                .as_ref()
                .is_some_and(|sidecar| sidecar.lifecycle == "pet");
        let opens_windows = plugin.manifest.autostart_declared().next().is_some();
        if !pet_sidecar && !opens_windows {
            continue;
        }
        let integrity = plugin_registry::check_integrity(app, id);
        if pet_sidecar {
            start_persistent_sidecar(app, &plugin, &integrity);
        }
        if !opens_windows {
            continue;
        }
        // Only official plugins with clean files may open a window without the
        // user asking for it; any other plugin still installs and opens it
        // from the menu.
        let windows = match &integrity {
            Ok(status) => plugin_registry::autostart_plan(id, status, &plugin.manifest),
            Err(error) => {
                log_window(
                    app,
                    &format!("{id}: edge window autostart skipped, integrity check failed: {error}"),
                );
                continue;
            }
        };
        if windows.is_empty() {
            let status = integrity.as_deref().unwrap_or_default();
            let reason = if plugin_registry::official_id_allowed(id) {
                format!("integrity {status}")
            } else {
                "not an official plugin".to_string()
            };
            log_window(
                app,
                &format!("{id}: edge window autostart skipped ({reason})"),
            );
            continue;
        }
        for window in windows {
            // Each window opens on its own thread: creating it can wait for a
            // sidecar to come up, which must not hold back the other windows
            // or the pet itself.
            let thread_app = app.clone();
            let plugin_id = plugin.manifest.id.clone();
            let window_id = window.id.clone();
            let label = format!("plugin-{}-{}", plugin_hash(&plugin_id), window_id);
            let spawned = std::thread::Builder::new()
                .name("edge-window-autostart".into())
                .spawn(move || {
                    wait_for_closed_window(&thread_app, &label);
                    if let Err(error) = open_plugin_window(&thread_app, &plugin_id, &window_id) {
                        log_window(
                            &thread_app,
                            &format!("window autostart failed for {plugin_id}/{window_id}: {error}"),
                        );
                    }
                });
            if spawned.is_err() {
                log_window(
                    app,
                    &format!(
                        "{}: edge window autostart thread failed for {}",
                        plugin.manifest.id, window.id
                    ),
                );
            }
        }
    }
}

/// 在后台线程启动随桌宠常驻的侧车与自启窗口，避免完整性校验与健康检查阻塞 UI 线程。
pub fn start_with_pet_background(app: &AppHandle) {
    let app_handle = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("plugin-startup".into())
        .spawn(move || start_with_pet(&app_handle))
    {
        log_window(app, &format!("plugin startup thread failed to spawn: {error}"));
    }
}

/// Start a plugin's `lifecycle: pet` sidecar when its files are intact. The
/// sidecar keeps running for the whole pet session even when no plugin window
/// is open; a plugin that fails the check is reported and left stopped.
fn start_persistent_sidecar(
    app: &AppHandle,
    plugin: &plugin_registry::InstalledPlugin,
    integrity: &Result<String, String>,
) {
    let report = |message: String| {
        let _ = fs::write(report_path("sidecar-autostart-error.log"), message);
    };
    match integrity {
        Ok(status) if status == "ok" => {}
        Ok(status) => {
            report(format!(
                "{}: integrity {status}; persistent sidecar not started",
                plugin.manifest.id
            ));
            return;
        }
        Err(error) => {
            report(format!(
                "{}: integrity check failed: {error}",
                plugin.manifest.id
            ));
            return;
        }
    }
    if let Ok(Some(spec)) = sidecar_spec(app, plugin) {
        if let Err(error) = plugin_sidecar::ensure(app, &spec) {
            report(format!("{}: {error}", plugin.manifest.id));
        }
    }
}

/// `prepare_replacement` asks the main thread to close a plugin's windows and
/// returns before they are gone. A window that is still there without a
/// session is one of those: reusing it would lose it to the pending close, so
/// give the main thread up to two seconds to finish the close.
fn wait_for_closed_window(app: &AppHandle, label: &str) {
    for _ in 0..200 {
        let has_session = app
            .state::<PluginState>()
            .0
            .lock()
            .map(|sessions| sessions.contains_key(label))
            // Unknown state: do not wait on a guess.
            .unwrap_or(true);
        if app.get_webview_window(label).is_none() || has_session {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn window_retries() -> &'static Mutex<HashMap<String, u8>> {
    static RETRIES: OnceLock<Mutex<HashMap<String, u8>>> = OnceLock::new();
    RETRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn log_window(app: &AppHandle, message: &str) {
    if let Ok(directory) = app.path().app_local_data_dir() {
        let path = directory.join("plugin-window.log");
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                file,
                "{} {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                message
            );
        }
    }
}

pub fn log_runtime_version(app: &AppHandle) {
    let version = tauri::webview_version().unwrap_or_else(|_| "unknown".into());
    log_window(app, &format!("webview runtime {version}"));
}

/// WebView2 returns RPC_E_DISCONNECTED when its runtime was updated while the
/// app kept running: existing windows still work, but new controllers cannot
/// attach to the old environment. Restarting the host is the only fix.
pub(crate) fn is_webview_disconnected(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("0x80010108") || lower.contains("rpc_e_disconnected")
}

#[cfg(windows)]
fn webview_child_pids() -> Vec<u32> {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut pids = Vec::new();
        let mut current = Process32FirstW(snapshot, &mut entry).is_ok();
        while current {
            let exe = String::from_utf16_lossy(&entry.szExeFile);
            if entry.th32ParentProcessID == std::process::id()
                && exe.trim_end_matches('\0').eq_ignore_ascii_case("msedgewebview2.exe")
            {
                pids.push(entry.th32ProcessID);
            }
            current = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        pids
    }
}

#[cfg(not(windows))]
fn webview_child_pids() -> Vec<u32> {
    Vec::new()
}

#[cfg(windows)]
fn terminate_processes(pids: &[u32]) {
    for pid in pids {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, *pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(not(windows))]
fn terminate_processes(_pids: &[u32]) {}


/// True when WebView2 actually created a renderer inside this window.
/// A failed controller creation leaves an empty WRY host and a blank window.
#[cfg(windows)]
fn webview_ready(window: &WebviewWindow) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetClientRect,
    };

    unsafe extern "system" fn find_renderer(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam.0 as *mut bool);
        let mut class = [0u16; 128];
        let length = GetClassNameW(hwnd, &mut class);
        if length > 0 {
            let name = String::from_utf16_lossy(&class[..length as usize]);
            if name == "Chrome_RenderWidgetHostHWND" {
                let mut rect = RECT::default();
                if GetClientRect(hwnd, &mut rect).is_ok()
                    && rect.right > 0
                    && rect.bottom > 0
                {
                    *found = true;
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let mut found = false;
    unsafe {
        let _ = EnumChildWindows(
            Some(hwnd),
            Some(find_renderer),
            LPARAM(&mut found as *mut bool as isize),
        );
    }
    found
}

#[cfg(not(windows))]
fn webview_ready(_window: &WebviewWindow) -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadyState {
    Ready,
    NotReady,
    Gone,
}

fn check_ready_on_main(app: &AppHandle, label: &str) -> ReadyState {
    let (tx, rx) = std::sync::mpsc::channel();
    let app_handle = app.clone();
    let label = label.to_string();
    if app
        .run_on_main_thread(move || {
            let state = match app_handle.get_webview_window(&label) {
                None => ReadyState::Gone,
                Some(window) => {
                    // 最小化或隐藏窗口的客户端矩形为 0×0，不应被误判为渲染器缺失而销毁重建。
                    let minimized = window.is_minimized().unwrap_or(false);
                    let visible = window.is_visible().unwrap_or(true);
                    if minimized || !visible || webview_ready(&window) {
                        ReadyState::Ready
                    } else {
                        ReadyState::NotReady
                    }
                }
            };
            let _ = tx.send(state);
        })
        .is_err()
    {
        return ReadyState::Gone;
    }
    rx.recv_timeout(Duration::from_secs(3))
        .unwrap_or(ReadyState::NotReady)
}

fn destroy_on_main(app: &AppHandle, label: &str) {
    let (tx, rx) = std::sync::mpsc::channel();
    let app_handle = app.clone();
    let label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = app_handle.get_webview_window(&label) {
            let _ = window.destroy();
        }
        if let Ok(mut sessions) = app_handle.state::<PluginState>().0.lock() {
            sessions.remove(&label);
        }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

/// Verify a freshly created plugin window got a real renderer. If WebView2
/// failed to attach, destroy it and retry once; this happens when a webview
/// is created re-entrantly from an IPC callback.
fn schedule_ready_check(app: AppHandle, label: String, plugin_id: String, window_id: String) {
    std::thread::spawn(move || {
        // 先在 1.5s 检查；若高负载下 WebView2 仍在初始化，再宽限轮询到 4.0s，
        // 避免误杀健康窗口。窗口若已被用户关闭（Gone）则立刻退出，绝不重新弹出。
        let waits_ms = [1_500u64, 500, 500, 500, 500, 500];
        for wait in waits_ms {
            std::thread::sleep(Duration::from_millis(wait));
            match check_ready_on_main(&app, &label) {
                ReadyState::Ready | ReadyState::Gone => {
                    if let Ok(mut retries) = window_retries().lock() {
                        retries.remove(&label);
                    }
                    return;
                }
                ReadyState::NotReady => {}
            }
        }
        let attempt = {
            let mut retries = window_retries()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let attempt = retries.entry(label.clone()).or_insert(0);
            *attempt += 1;
            *attempt
        };
        log_window(
            &app,
            &format!("window {label} has no renderer after 4.0s (attempt {attempt})"),
        );
        destroy_on_main(&app, &label);
        if attempt >= 2 {
            log_window(&app, &format!("window {label} gave up after retry"));
            return;
        }
        if let Err(error) = open_plugin_window(&app, &plugin_id, &window_id) {
            log_window(&app, &format!("window {label} retry failed: {error}"));
        }
    });
}

pub fn open_plugin_window(
    app: &AppHandle,
    plugin_id: &str,
    window_id: &str,
) -> Result<String, String> {
    open_plugin_window_with_activation(app, plugin_id, window_id, None)
}

fn open_plugin_window_with_activation(
    app: &AppHandle,
    plugin_id: &str,
    window_id: &str,
    activation: Option<ActivationSource>,
) -> Result<String, String> {
    let plugin = plugin_registry::resolve(app, plugin_id)?;
    let window = plugin
        .manifest
        .contributes
        .windows
        .iter()
        .find(|window| window.id == window_id)
        .ok_or_else(|| format!("window not found: {window_id}"))?;

    let sidecar = sidecar_spec(app, &plugin)?;

    let is_popup = window.role() == Some(plugin_registry::POPUP_ROLE);
    let is_edge = window.is_edge();
    let placement = if is_popup {
        // Manifest validation: only an edge window may leave `height` out.
        let height = window.height.unwrap_or_default();
        Some(popup_placement(app, window.width, height)?)
    } else {
        None
    };
    let label = format!("plugin-{}-{}", plugin_hash(plugin_id), window_id);
    if is_popup {
        remember_popup_size(&label, window.width, window.height.unwrap_or_default());
    }
    if let Some(existing) = app.get_webview_window(&label) {
        if is_edge {
            // Never focused: the window may be opened by the menu, by
            // `window.open` or on its own while the user works elsewhere.
            if let Err(error) = crate::edge_window::reopen(&existing, window.width) {
                log_window(
                    app,
                    &format!("window {label} could not be shown again: {error}"),
                );
            }
        } else {
            if let Some(place) = placement.as_ref() {
                let _ = existing.set_size(tauri::LogicalSize::new(window.width, place.height));
                let _ = existing.set_position(PhysicalPosition::new(place.x, place.y));
            }
            let _ = existing.show();
            let _ = existing.unminimize();
            let _ = existing.set_focus();
            if is_popup {
                let _ = existing.set_zoom(1.0);
            }
        }
        if let Some(source) = activation {
            dispatch_activation(&existing, source);
        }
        // A failed earlier creation may have left an empty WebView2 host.
        // The check replaces such a window without asking the user to close it.
        schedule_ready_check(
            app.clone(),
            label.clone(),
            plugin_id.to_string(),
            window_id.to_string(),
        );
        if let Some(spec) = &sidecar {
            if let Err(error) = plugin_sidecar::ensure(app, spec) {
                log_window(app, &format!("window {label} sidecar ensure failed: {error}"));
            }
        }
        return Ok(label);
    }

    let token = new_token();
    {
        let state = app.state::<PluginState>();
        let mut sessions = state.0.lock().map_err(|_| "plugin state poisoned")?;
        sessions.insert(
            label.clone(),
            Session {
                token: token.clone(),
                plugin_id: plugin_id.to_string(),
            },
        );
    }

    let ui = window.ui.as_deref().unwrap_or(&plugin.manifest.entry.ui);
    let (url_text, prefix) = if window_id == "management" && !is_popup {
        (
            format!(
                "http://plugin.localhost/{}/management/index.html",
                plugin_id
            ),
            format!("/{}/management/", plugin_id),
        )
    } else {
        (
            format!(
                "http://plugin.localhost/{}/{}/{}",
                plugin_id, window_id, ui
            ),
            format!("/{}/", plugin_id),
        )
    };
    let url: tauri::Url = url_text.parse().map_err(|_| "invalid plugin URL")?;
    let init = format!(
        "window.__PLUGIN_TOKEN__ = {:?}; window.__PLUGIN_ID__ = {:?}; \
         window.__PLUGIN_WINDOW_ID__ = {:?};",
        token, plugin_id, window_id
    );

    let inner_height = if let Some(place) = placement.as_ref() {
        place.height
    } else if is_edge {
        // Any valid size: the window is docked to the work area before it is shown.
        crate::edge_window::PLACEHOLDER_HEIGHT
    } else {
        window.height.unwrap_or_default()
    };
    let title = window.title.as_deref().unwrap_or(&plugin.manifest.name);
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title)
        .inner_size(window.width, inner_height)
        .initialization_script(&init)
        .on_navigation(move |url| {
            url.host_str() == Some("plugin.localhost") && url.path().starts_with(&prefix)
        });
    if is_popup || is_edge {
        builder = builder
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .visible(false);
    }
    if is_edge {
        // Shown without focus (`edge_window::change_without_activation`) and
        // positioned by logical pixels, so the page must not be zoomable.
        // Its size is the host's to set: maximizing or minimizing a window
        // without a taskbar button would leave it off screen or covering the
        // display, with no way back.
        // `focused(false)` also reaches the webview: created with the default,
        // WebView2 is told to take the keyboard focus the moment it is made.
        builder = builder
            .focusable(false)
            .focused(false)
            .maximizable(false)
            .minimizable(false)
            .zoom_hotkeys_enabled(false);
    }
    // An edge window is sized by the host, so minimum sizes do not apply to it.
    if !is_popup && !is_edge {
        if let (Some(min_width), Some(min_height)) = (window.min_width, window.min_height) {
            builder = builder.min_inner_size(min_width, min_height);
        }
    }

    if is_edge {
        // The page can run its first `window.setRegions` before build()
        // returns. Reserve the label now so that call is recognized as coming
        // from an edge window; launch() attaches the native handle afterwards.
        crate::edge_window::reserve(app, &label, window.width);
    }

    let known_children = webview_child_pids();
    match builder.build() {
        Ok(built) => {
            crate::window_recovery::attach_plugin(&built, is_popup || is_edge, is_edge);
            if is_edge {
                // Docked, click-through everywhere and on screen without focus.
                if let Err(error) = crate::edge_window::launch(app, &built, window.width) {
                    log_window(app, &format!("window {label} could not be docked: {error}"));
                    discard_window(app, &label);
                    return Err(error);
                }
            } else if let Some(place) = placement.as_ref() {
                let _ = built.set_position(PhysicalPosition::new(place.x, place.y));
                let _ = built.show();
                let _ = built.set_focus();
                let _ = built.set_zoom(1.0);
            }
            schedule_ready_check(
                app.clone(),
                label.clone(),
                plugin_id.to_string(),
                window_id.to_string(),
            );
            if let Some(spec) = &sidecar {
                if let Err(error) = plugin_sidecar::ensure(app, spec) {
                    log_window(app, &format!("window {label} sidecar ensure failed: {error}"));
                }
            }
            Ok(label)
        }
        Err(error) => {
            let detail = error.to_string();
            let disconnected = is_webview_disconnected(&detail);
            if disconnected {
                log_window(
                    app,
                    &format!(
                        "window {label} build failed: webview_runtime_updated runtime={} detail={detail}",
                        tauri::webview_version().unwrap_or_else(|_| "unknown".into())
                    ),
                );
            } else {
                log_window(app, &format!("window {label} build failed: {detail}"));
            }
            // A failed controller creation can leave a WebView2 browser process
            // that never attaches to a window. Terminate only the ones spawned
            // during this attempt; the host's own browser process predates it.
            let spawned: Vec<u32> = webview_child_pids()
                .into_iter()
                .filter(|pid| !known_children.contains(pid))
                .collect();
            if !spawned.is_empty() {
                log_window(
                    app,
                    &format!("window {label} cleanup terminated {:?}", spawned),
                );
                terminate_processes(&spawned);
            }
            discard_window(app, &label);
            if disconnected {
                Err("webview_runtime_updated".into())
            } else {
                Err(detail)
            }
        }
    }
}

/// Remove a plugin window that failed to open, along with its session.
fn discard_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.destroy();
    }
    if let Ok(mut sessions) = app.state::<PluginState>().0.lock() {
        sessions.remove(label);
    }
    // Also drops an edge window reserved before a build that failed.
    crate::edge_window::forget(app, label);
    crate::window_recovery::forget(label);
}

#[tauri::command]
pub async fn plugin_open_window(
    app: AppHandle,
    plugin_id: String,
    window_id: String,
    source: Option<String>,
) -> Result<String, String> {
    // Only the three explicit activation paths ask for an event. Host UI such
    // as the plugin store may open a window without claiming it was window.open.
    let activation = command_activation(source.as_deref())?;
    // Do not create a WebView2 window inside the IPC callback: that can leave
    // the new controller with a top-level about:blank surface (white window).
    // A blocking worker goes through Tauri's main-thread dispatch instead.
    tauri::async_runtime::spawn_blocking(move || {
        open_plugin_window_with_activation(&app, &plugin_id, &window_id, activation)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn plugin_install_local(app: AppHandle, zip_path: String) -> Result<PluginView, String> {
    let path = Path::new(&zip_path);
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let root = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    // Validate and unpack before stopping anything that is already running.
    let staged = plugin_registry::stage_bytes(&root, &bytes)?;
    prepare_replacement(&app, &staged.manifest.id);
    let plugin = plugin_registry::commit_staged_for_app(staged, "local", &app)?;
    start_with_pet_background(&app);
    Ok(plugin_registry::view(&plugin))
}

fn current_menu_hidden(app: &AppHandle, plugin: &plugin_registry::InstalledPlugin) -> bool {
    app.state::<MenuVisibilityState>()
        .hidden(&plugin.manifest.id, plugin.manifest.menu_hidden())
}

/// Safety net for when a plugin loses its last window (closed by the user,
/// Alt+F4, crash or watchdog cleanup): if the plugin's menu entry is hidden,
/// reveal it again so the user always has a way back into the plugin. The
/// manifest default is consulted when the plugin is still installed; a
/// runtime override (even for an unresolvable plugin) is still restored
/// because the stored visibility maps directly to hidden `true`. Returns
/// true when the state changed and an event was emitted.
pub fn restore_menu_visibility_if_hidden(app: &AppHandle, plugin_id: &str) -> bool {
    let manifest_hidden = plugin_registry::resolve(app, plugin_id)
        .map(|plugin| plugin.manifest.menu_hidden())
        .unwrap_or(false);
    let changed = app
        .state::<MenuVisibilityState>()
        .restore_visible_if_hidden(plugin_id, manifest_hidden);
    if changed {
        let _ = app.emit(
            MENU_CHANGED_EVENT,
            json!({ "pluginId": plugin_id, "visible": true }),
        );
    }
    changed
}

#[tauri::command]
pub fn plugin_list(app: AppHandle) -> Result<Vec<PluginView>, String> {
    plugin_registry::list(&app).map(|plugins| {
        plugins
            .iter()
            .map(|plugin| {
                plugin_registry::view_with_menu_hidden(
                    plugin,
                    current_menu_hidden(&app, plugin),
                )
            })
            .collect()
    })
}

#[tauri::command]
pub fn plugin_uninstall(app: AppHandle, plugin_id: String) -> Result<(), String> {
    prepare_replacement(&app, &plugin_id);
    plugin_registry::uninstall(&app, &plugin_id)
}

#[tauri::command]
pub fn plugin_rollback(app: AppHandle, plugin_id: String) -> Result<PluginView, String> {
    prepare_replacement(&app, &plugin_id);
    let plugin = plugin_registry::rollback(&app, &plugin_id)?;
    start_with_pet_background(&app);
    Ok(plugin_registry::view(&plugin))
}

#[tauri::command]
pub async fn plugin_rpc(
    window: WebviewWindow,
    token: String,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    if method == "window.setRegions" {
        // Take the per-window ordering lock before entering the blocking pool.
        // Otherwise two concurrent calls can be applied out of order and an
        // older region set can overwrite a newer one.
        let _guard = crate::edge_window::region_call_guard(&window).await;
        return tauri::async_runtime::spawn_blocking(move || {
            plugin_rpc_blocking(window, token, method, params)
        })
        .await
        .map_err(|error| error.to_string())?;
    }
    // Sidecar calls block on reqwest; keep them off the command thread so a
    // long endpoint cannot freeze other plugin windows or the pet.
    tauri::async_runtime::spawn_blocking(move || plugin_rpc_blocking(window, token, method, params))
        .await
        .map_err(|error| error.to_string())?
}

fn plugin_rpc_blocking(
    window: WebviewWindow,
    token: String,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    let label = window.label().to_string();
    if !label.starts_with("plugin-") {
        return Err(format!("plugin_rpc called from non-plugin window: {label}"));
    }
    let state = window.state::<PluginState>();
    let sessions = state.0.lock().map_err(|_| "plugin state poisoned")?;
    let session = sessions
        .get(&label)
        .ok_or_else(|| "plugin session missing".to_string())?;
    if session.token != token {
        return Err("invalid session token".into());
    }
    let plugin_id = session.plugin_id.clone();
    drop(sessions);

    match method.as_str() {
        "ping" => Ok(json!({
            "ok": true,
            "plugin_id": plugin_id,
            "method": method,
            "params": params,
        })),
        "plugin.info" => {
            let plugin = plugin_registry::resolve(&window.app_handle(), &plugin_id)?;
            serde_json::to_value(plugin_registry::view_with_menu_hidden(
                &plugin,
                current_menu_hidden(&window.app_handle(), &plugin),
            ))
            .map_err(|error| error.to_string())
        }
        "window.close" => {
            window.close().map_err(|error| error.to_string())?;
            Ok(json!({ "ok": true }))
        }
        "menu.setVisible" => {
            let visible = window
                .state::<MenuVisibilityState>()
                .set_visible(&plugin_id, params.as_ref())?;
            window
                .app_handle()
                .emit(
                    MENU_CHANGED_EVENT,
                    json!({ "pluginId": plugin_id, "visible": visible }),
                )
                .map_err(|error| error.to_string())?;
            Ok(json!({ "ok": true }))
        }
        "window.setRegions" => {
            // Where in the calling window clicks reach the page, and where it
            // is told about the cursor. Only an edge window passes clicks
            // through anywhere, so only one has anything to report.
            crate::edge_window::set_regions(&window, params.as_ref())?;
            Ok(json!({ "ok": true }))
        }
        "window.open" => {
            let params = params.ok_or_else(|| "window.open requires params".to_string())?;
            let window_id = params
                .get("windowId")
                .and_then(Value::as_str)
                .ok_or_else(|| "window.open requires windowId".to_string())?;
            let plugin = plugin_registry::resolve(&window.app_handle(), &plugin_id)?;
            if !plugin
                .manifest
                .contributes
                .windows
                .iter()
                .any(|window| window.id == window_id)
            {
                return Err(format!("window not contributed: {window_id}"));
            }
            // 在后台线程中异步创建窗口，避免 `plugin_sidecar::ensure` 或 WebView2 初始化阻塞主线程。
            let app = window.app_handle().clone();
            let queued_plugin = plugin_id.clone();
            let queued_window = window_id.to_string();
            let _ = std::thread::Builder::new()
                .name("plugin-window-open".into())
                .spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if let Err(error) = open_plugin_window_with_activation(
                        &app,
                        &queued_plugin,
                        &queued_window,
                        Some(ActivationSource::WindowOpen),
                    ) {
                        log_window(
                            &app,
                            &format!(
                                "window.open failed for {queued_plugin}/{queued_window}: {error}"
                            ),
                        );
                        let _ = fs::write(report_path("p4b-open-error.log"), error);
                    }
                });
            Ok(json!({ "ok": true, "queued": true, "windowId": window_id }))
        }
        "sidecar.status" => plugin_sidecar::status(&window.app_handle(), &plugin_id),
        "sidecar.health" => plugin_sidecar::health(&window.app_handle(), &plugin_id),
        "sidecar.call" => {
            let params = params.ok_or_else(|| "sidecar.call requires params".to_string())?;
            let endpoint_id = params
                .get("endpointId")
                .and_then(Value::as_str)
                .ok_or_else(|| "sidecar.call requires endpointId".to_string())?;
            let args = params.get("params").cloned().unwrap_or_else(|| json!({}));
            let app = window.app_handle();
            match plugin_sidecar::call(&app, &plugin_id, endpoint_id, args.clone()) {
                // The window opens before the sidecar is ready, so the first
                // call from a plugin page may arrive too early. Start it once
                // and retry instead of surfacing `not_running` to the UI.
                Err(error) if error.contains("\"not_running\"") => {
                    if let Ok(plugin) = plugin_registry::resolve(&app, &plugin_id) {
                        if let Some(spec) = sidecar_spec(&app, &plugin)? {
                            plugin_sidecar::ensure(&app, &spec)?;
                            return plugin_sidecar::call(&app, &plugin_id, endpoint_id, args);
                        }
                    }
                    Err(error)
                }
                other => other,
            }
        }
        "sidecar.restart" => {
            let app = window.app_handle();
            let plugin = plugin_registry::resolve(&app, &plugin_id)?;
            match sidecar_spec(&app, &plugin)? {
                Some(spec) => plugin_sidecar::restart(&app, &spec)
                    .map(|_| json!({ "ok": true }))
                    .map_err(|error| plugin_sidecar::rpc_error("not_running", &error, false)),
                None => Err(plugin_sidecar::rpc_error(
                    "not_running",
                    "plugin has no sidecar",
                    false,
                )),
            }
        }
        _ => Err(format!("unsupported plugin method: {method}")),
    }
}

pub fn forget(app: &AppHandle, label: &str) -> Option<String> {
    crate::window_recovery::forget(label);
    if let Ok(mut sessions) = app.state::<PluginState>().0.lock() {
        return sessions.remove(label).map(|session| session.plugin_id);
    }
    None
}

pub fn has_windows_for_plugin(app: &AppHandle, plugin_id: &str) -> bool {
    if let Ok(sessions) = app.state::<PluginState>().0.lock() {
        return sessions
            .values()
            .any(|session| session.plugin_id == plugin_id);
    }
    false
}

/// Stop the plugin's sidecar and close its windows before replacing/removing
/// the installed files. Sessions are dropped even if a window close fails so a
/// stale label cannot keep the sidecar alive.
pub fn prepare_replacement(app: &AppHandle, plugin_id: &str) {
    plugin_sidecar::stop(app, plugin_id);
    app.state::<MenuVisibilityState>().remove(plugin_id);
    let prefix = format!("plugin-{}-", plugin_hash(plugin_id));
    let windows: Vec<WebviewWindow> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(&prefix))
        .map(|(_, window)| window)
        .collect();
    for window in windows {
        let _ = window.close();
    }
    if let Ok(mut sessions) = app.state::<PluginState>().0.lock() {
        sessions.retain(|label, _| !label.starts_with(&prefix));
    }
    crate::edge_window::forget_prefix(app, &prefix);
}

pub fn protocol(app: &AppHandle, request: http::Request<Vec<u8>>) -> http::Response<Vec<u8>> {
    let path = request.uri().path().to_string();
    if request.method() == http::Method::POST {
        let target = match path.as_str() {
            "/__p1_report" => Some("p1-hello-report.json"),
            "/__p2_report" => Some("p2-hello-report.json"),
            "/__p3_report" => Some("p3-hello-report.json"),
            "/__p4_report" => Some("p4-todo-report.json"),
            "/__p4real_report" => Some("p4-real-report.json"),
            "/__p4real2_report" => Some("p4-real-2-report.json"),
            "/__p4b_report" => Some("p4b-management-report.json"),
            _ => None,
        };
        if let Some(name) = target {
            let _ = fs::write(report_path(name), request.body());
            return http::Response::builder()
                .status(200)
                .header("content-type", "text/plain")
                .body(b"ok".to_vec())
                .unwrap();
        }
    }

    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if segments.len() >= 2 && segments[1] == "management" {
        let plugin_id = segments[0];
        let rest = if segments.len() > 2 {
            segments[2..].join("/")
        } else {
            "index.html".to_string()
        };
        // New plugin packages ship their own management UI. Older packages
        // keep the legacy web page through the sidecar proxy.
        if request.method() == http::Method::GET {
            if let Ok(plugin) = plugin_registry::resolve(app, plugin_id) {
                let ui = plugin
                    .manifest
                    .contributes
                    .windows
                    .iter()
                    .find(|window| window.id == "management")
                    .and_then(|window| window.ui.as_deref())
                    .unwrap_or("ui/management/index.html");
                let file = if rest.is_empty() || rest == "index.html" {
                    ui.to_string()
                } else {
                    let base = ui.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                    if base.is_empty() {
                        rest.clone()
                    } else {
                        format!("{base}/{rest}")
                    }
                };
                if let Ok(bytes) = plugin_registry::read_ui_file(&plugin, &file) {
                    return http::Response::builder()
                        .status(200)
                        .header("content-type", plugin_registry::content_type(&file))
                        .header("content-security-policy", PLUGIN_CSP)
                        .body(bytes)
                        .unwrap();
                }
            }
        }
        return management_proxy(app, plugin_id, &rest, &request);
    }

    // The legacy page uses root-absolute asset/API URLs. Resolve them through
    // the management window's Referer so scripts, icons and media still load.
    if path.starts_with("/api/")
        || path.starts_with("/js/")
        || path == "/icon.svg"
        || path == "/manifest.webmanifest"
    {
        if let Some(plugin_id) = management_plugin_from_referer(app, &request) {
            return management_proxy(app, &plugin_id, path.trim_start_matches('/'), &request);
        }
    }

    if request.method() == http::Method::GET && segments.len() >= 3 {
        let plugin_id = segments[0];
        // Management pages live in ui/management and reference ../assets;
        // map /{id}/assets/... to ui/assets/... instead of dropping "assets".
        let rest = if segments[1] == "assets" {
            format!("ui/{}", segments[1..].join("/"))
        } else {
            segments[2..].join("/")
        };
        if let Ok(plugin) = plugin_registry::resolve(app, plugin_id) {
            if let Ok(bytes) = plugin_registry::read_ui_file(&plugin, &rest) {
                return http::Response::builder()
                    .status(200)
                    .header("content-type", plugin_registry::content_type(&rest))
                    .header("content-security-policy", PLUGIN_CSP)
                    .body(bytes)
                    .unwrap();
            }
        }
    }

    http::Response::builder()
        .status(404)
        .body(Vec::new())
        .unwrap()
}

fn management_plugin_from_referer(app: &AppHandle, request: &http::Request<Vec<u8>>) -> Option<String> {
    let referer = request.headers().get("referer")?.to_str().ok()?;
    let url = tauri::Url::parse(referer).ok()?;
    if url.host_str() != Some("plugin.localhost") {
        return None;
    }
    let segments: Vec<&str> = url.path().trim_start_matches('/').split('/').collect();
    if segments.len() < 2 || segments[1] != "management" {
        return None;
    }
    let plugin_id = segments[0].to_string();
    let plugin = plugin_registry::resolve(app, &plugin_id).ok()?;
    if plugin
        .manifest
        .contributes
        .windows
        .iter()
        .any(|window| window.id == "management")
    {
        Some(plugin_id)
    } else {
        None
    }
}

fn management_api_allowed(method: &http::Method, path: &str) -> bool {
    let clean = path.split('?').next().unwrap_or(path);
    let parts: Vec<&str> = clean.trim_start_matches('/').split('/').collect();
    if parts.len() == 5
        && parts[0] == "api"
        && parts[1] == "tasks"
        && parts[3] == "media"
        && parts[2].chars().all(|ch| ch.is_ascii_digit())
        && parts[4].chars().all(|ch| ch.is_ascii_hexdigit())
    {
        return method.as_str() == "GET";
    }
    if method.as_str() == "GET" {
        return matches!(
            clean,
            "/api/tasks"
                | "/api/overview"
                | "/api/meta"
                | "/api/settings"
                | "/api/health"
                | "/api/dingtalk/status"
                | "/api/wechat/status"
                | "/api/napcat/status"
                | "/api/chaoxing/status"
                | "/api/chaoxing/cookie/status"
                | "/api/notices"
                | "/api/announcements"
                | "/api/groups/suggest"
                | "/api/qq/groups/status"
        );
    }
    if method.as_str() == "POST" {
        return clean == "/api/settings";
    }
    false
}

fn management_proxy(
    app: &AppHandle,
    plugin_id: &str,
    rest: &str,
    request: &http::Request<Vec<u8>>,
) -> http::Response<Vec<u8>> {
    let rest = rest.trim_start_matches('/');
    let (sidecar_path, is_api) = if rest.is_empty() || rest == "index.html" {
        ("/index.html".to_string(), false)
    } else if rest.starts_with("js/") || rest == "icon.svg" || rest == "manifest.webmanifest" {
        (format!("/{rest}"), false)
    } else if rest.starts_with("api/") {
        (format!("/{rest}"), true)
    } else {
        return http::Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap();
    };
    if request.method() != http::Method::GET && request.method() != http::Method::POST {
        return http::Response::builder()
            .status(405)
            .body(Vec::new())
            .unwrap();
    }
    if is_api && !management_api_allowed(request.method(), &sidecar_path) {
        return http::Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap();
    }
    let query = request.uri().query().unwrap_or("");
    let target = if query.is_empty() {
        sidecar_path
    } else {
        format!("{sidecar_path}?{query}")
    };
    let body = if request.method() == http::Method::POST {
        Some(request.body().clone())
    } else {
        None
    };
    match plugin_sidecar::proxy(app, plugin_id, request.method().as_str(), &target, body) {
        Ok(proxy) => http::Response::builder()
            .status(http::StatusCode::from_u16(proxy.status).unwrap_or(http::StatusCode::BAD_GATEWAY))
            .header("content-type", proxy.content_type)
            .header("cache-control", "no-store")
            .body(proxy.body)
            .unwrap(),
        Err(error) => http::Response::builder()
            .status(http::StatusCode::BAD_GATEWAY)
            .header("content-type", "text/plain; charset=utf-8")
            .body(error.into_bytes())
            .unwrap(),
    }
}

pub fn open_hello_if_requested(app: &AppHandle) {
    if std::env::var("PET_PLUGIN_HELLO").ok().as_deref() == Some("1") {
        if let Err(error) = open_plugin_window(app, "com.desktopcompanion.hello", "hello") {
            let _ = fs::write(report_path("p3-open-error.log"), error);
        }
    }
}

pub fn open_todo_if_requested(app: &AppHandle) {
    if std::env::var("PET_PLUGIN_TODO").ok().as_deref() == Some("1") {
        if let Err(error) = open_plugin_window(app, "com.desktopcompanion.todo", "popup") {
            let _ = fs::write(report_path("p4-open-error.log"), error);
        }
    }
}

pub fn open_todo_management_if_requested(app: &AppHandle) {
    if std::env::var("PET_PLUGIN_TODO_MANAGEMENT").ok().as_deref() == Some("1") {
        if let Err(error) = open_plugin_window(app, "com.desktopcompanion.todo", "management") {
            let _ = fs::write(report_path("p4b-open-error.log"), error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{activation_script, command_activation, is_webview_disconnected, ActivationSource};

    #[test]
    fn activation_sources_are_explicit_and_events_carry_the_source() {
        assert_eq!(ActivationSource::parse("menu"), Ok(ActivationSource::Menu));
        assert_eq!(
            ActivationSource::parse("settings"),
            Ok(ActivationSource::Settings)
        );
        assert_eq!(
            ActivationSource::parse("window.open"),
            Ok(ActivationSource::WindowOpen)
        );
        assert!(ActivationSource::parse("plugin").is_err());
        assert_eq!(command_activation(None), Ok(None));
        assert_eq!(command_activation(Some("menu")), Ok(Some(ActivationSource::Menu)));
        assert!(command_activation(Some("store")).is_err());

        for (source, expected) in [
            (ActivationSource::Menu, "menu"),
            (ActivationSource::Settings, "settings"),
            (ActivationSource::WindowOpen, "window.open"),
        ] {
            let script = activation_script(source).unwrap();
            assert!(script.contains("new CustomEvent(\"pluginactivate\""));
            assert!(script.contains(&format!("{{\"source\":\"{expected}\"}}")));
        }
    }

    #[test]
    fn detects_disconnected_webview_errors() {
        assert!(is_webview_disconnected(
            "runtime error: failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80010108), message: \"disconnected\" })"
        ));
        assert!(is_webview_disconnected("RPC_E_DISCONNECTED"));
        assert!(!is_webview_disconnected("failed to create webview: runtime missing"));
    }
}
