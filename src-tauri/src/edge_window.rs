// 贴边窗口（清单 `role: "edge"`）：贴在主显示器工作区右上角的透明置顶窗口。
// 位置计算是不依赖窗口的纯函数；上屏和之后的每次状态改动都不抢键盘焦点；
// 显示器、缩放或工作区变化时由一个轻量监视线程重新贴边。
// 插件上报交互区域和悬停区域之后（`window.setRegions`），另一个线程按固定频率看
// 光标在哪，照纯函数的判定切换穿透、给页面派发悬停事件。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::edge_regions::{self, Established, Regions};
#[cfg(windows)]
use crate::edge_regions::HoverChange;
use crate::surface::PhysicalBounds;

/// Where an edge window sits on the desktop, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgePlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Dock a window `logical_width` wide to the top-right corner of `work_area`.
///
/// `scale` is the display scale the window is shown at: it turns the manifest's
/// logical width into pixels. The height is always the work area's, so the
/// window reaches from the top of the screen down to the taskbar.
pub fn edge_placement(work_area: PhysicalBounds, scale: f64, logical_width: f64) -> EdgePlacement {
    let width = physical_width(logical_width, scale).min(work_area.width.max(1));
    EdgePlacement {
        x: (i64::from(work_area.x) + i64::from(work_area.width.saturating_sub(width)))
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        y: work_area.y,
        width,
        height: work_area.height,
    }
}

fn physical_width(logical_width: f64, scale: f64) -> u32 {
    if !logical_width.is_finite() || !scale.is_finite() || logical_width <= 0.0 || scale <= 0.0 {
        return 1;
    }
    (logical_width * scale)
        .round()
        .clamp(1.0, f64::from(u32::MAX)) as u32
}

/// Any valid height for the moment between creating an edge window and docking
/// it: the dock replaces it with the work-area height before anything is shown.
pub const PLACEHOLDER_HEIGHT: f64 = 600.0;

/// Scale and work area of the primary display, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DisplaySnapshot {
    scale: f64,
    work_area: PhysicalBounds,
}

fn primary_display(app: &AppHandle) -> Result<Option<DisplaySnapshot>, String> {
    let monitor = app.primary_monitor().map_err(|error| error.to_string())?;
    Ok(monitor.map(|monitor| {
        let area = monitor.work_area();
        DisplaySnapshot {
            scale: monitor.scale_factor(),
            work_area: PhysicalBounds {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            },
        }
    }))
}

/// Move and resize an edge window onto the top-right corner of the primary
/// display. Returns where it was put and the display scale it got.
fn dock_at_primary_display(
    window: &WebviewWindow,
    logical_width: f64,
) -> Result<(EdgePlacement, f64), String> {
    let display = primary_display(window.app_handle())?
        .ok_or("no primary monitor available for edge window")?;
    let place = edge_placement(display.work_area, display.scale, logical_width);
    window
        .set_size(PhysicalSize::new(place.width, place.height))
        .map_err(|error| error.to_string())?;
    window
        .set_position(PhysicalPosition::new(place.x, place.y))
        .map_err(|error| error.to_string())?;
    Ok((place, display.scale))
}

pub fn dock(window: &WebviewWindow, logical_width: f64) -> Result<EdgePlacement, String> {
    let (place, scale) = dock_at_primary_display(window, logical_width)?;
    // The display may have changed its scale since the page was last aligned.
    align_webview_scale(window, scale);
    Ok(place)
}

/// Apply a change to an edge window's window flags (showing it, switching
/// click-through, ...) without letting the change take the keyboard focus away
/// from what the user is doing. Every flag change on an edge window must go
/// through here.
///
/// tao re-shows a visible window with `SW_SHOW` after every flag change
/// (`WindowFlags::apply_diff`), and `SW_SHOW` activates an activatable window.
/// Edge windows are therefore created with tao's "focusable" flag off, which
/// makes every flag change harmless; `make_activatable` restores the real
/// window style once the change is on screen.
///
/// Off the main thread the change is only queued and applied later on the main
/// thread, in the order it was queued. So the style is restored by a task
/// queued behind it, never directly: doing it here would run first, and the
/// queued change would put the "do not activate" style back for good. It also
/// keeps every style edit on the main thread, where flag changes are applied
/// one at a time and cannot overwrite each other.
pub fn change_without_activation<R>(
    window: &WebviewWindow,
    change: impl FnOnce(&WebviewWindow) -> R,
) -> R {
    let result = change(window);
    let target = window.clone();
    let _ = window
        .app_handle()
        .run_on_main_thread(move || make_activatable(&target));
    result
}

/// Clear the "do not activate on click" style tao keeps writing back, so a
/// click inside the window still gives the page its keyboard focus.
#[cfg(windows)]
fn make_activatable(window: &WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let no_activate = WS_EX_NOACTIVATE.0 as isize;
        if style & no_activate == 0 {
            return;
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !no_activate);
        if let Err(error) = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        ) {
            crate::plugin_host::log_window(
                window.app_handle(),
                &format!(
                    "edge window {} could not be made activatable: {error}",
                    window.label()
                ),
            );
        }
    }
}

#[cfg(not(windows))]
fn make_activatable(window: &WebviewWindow) {
    // Only Windows activates a window when it is re-shown; elsewhere the
    // window is simply focusable again.
    let _ = window.set_focusable(true);
}

/// Keep the page's CSS pixels equal to the window's logical pixels. WebView2
/// scales pages by the monitor DPI times the system text size; an edge window
/// is placed and sized in logical pixels, so the two have to agree or content
/// is cropped and the regions a plugin reports do not line up.
fn align_webview_scale(window: &WebviewWindow, scale: f64) {
    #[cfg(windows)]
    crate::raster_probe::apply(window, scale);
    #[cfg(not(windows))]
    let _ = (window, scale);
}

/// Edge windows that exist right now, keyed by Tauri window label.
#[derive(Default)]
pub struct EdgeWindows(pub Mutex<HashMap<String, EdgeWindow>>);

static NEXT_EDGE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// An edge window that exists right now.
pub struct EdgeWindow {
    /// Distinguishes a window from a later window that reuses the same label.
    pub generation: u64,
    /// The manifest width, in logical pixels.
    pub logical_width: f64,
    /// Native window handle, read once when the window is registered. Reading
    /// it through Tauri from another thread waits for the main thread, and the
    /// cursor loop needs it about thirty times a second.
    #[cfg(windows)]
    pub hwnd: isize,
    /// The regions the plugin reported with `window.setRegions`. `None` until
    /// it does: such a window passes every click through and needs no watching.
    pub regions: Option<Regions>,
    /// Whether clicks were last made to pass through this window, and which
    /// hover zones its page was last told the cursor is in.
    pub established: Established,
    /// `window.setRegions` calls for this window are applied in call order,
    /// even though the rest of `plugin_rpc` runs on the blocking pool.
    pub region_calls: Arc<AsyncMutex<()>>,
    /// False between `reserve` and `register`, while the native WebView is
    /// still being built. The display watcher must not forget such a placeholder.
    attached: bool,
}

impl EdgeWindow {
    fn new(logical_width: f64) -> Self {
        Self {
            generation: NEXT_EDGE_GENERATION.fetch_add(1, Ordering::Relaxed),
            logical_width,
            #[cfg(windows)]
            hwnd: 0,
            regions: None,
            established: Established::default(),
            region_calls: Arc::new(AsyncMutex::new(())),
            attached: false,
        }
    }
}

fn registry(app: &AppHandle) -> MutexGuard<'_, HashMap<String, EdgeWindow>> {
    // `inner` lends the managed value for as long as `app` is borrowed, so the
    // guard can leave this function; going through `Deref` would tie it to a
    // temporary that dies here.
    app.state::<EdgeWindows>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_edge(app: &AppHandle, label: &str) -> bool {
    registry(app).contains_key(label)
}

/// Put an edge window in the registry before its WebView is built. The page
/// can call `window.setRegions` as soon as its scripts run, which may be before
/// `builder.build()` returns; reserving the label here keeps that first legal
/// call from being mistaken for a call from an ordinary window. The display
/// watcher starts only after the native window has been attached.
pub fn reserve(app: &AppHandle, label: &str, logical_width: f64) {
    registry(app).insert(label.to_string(), EdgeWindow::new(logical_width));
}

fn register(app: &AppHandle, window: &WebviewWindow, logical_width: f64) {
    #[cfg(windows)]
    let hwnd = window.hwnd().map(|handle| handle.0 as isize).ok();
    let start = {
        let mut windows = registry(app);
        let entry = windows
            .entry(window.label().to_string())
            .or_insert_with(|| EdgeWindow::new(logical_width));
        entry.logical_width = logical_width;
        entry.attached = true;
        #[cfg(windows)]
        {
            entry.hwnd = hwnd.unwrap_or(0);
        }
        // Keep `regions`: the page may already have reported them while the
        // WebView was being built.
        // Read while the registry is locked: the watcher decides whether to
        // exit under the same lock, so it cannot miss this window.
        !WATCHING.swap(true, Ordering::AcqRel)
    };
    if start {
        start_watcher(app);
    }
    // A running cursor loop may have been idle or waiting for the native
    // handle; let it look at the newly attached window right away.
    notify_cursor_wake();
}

pub fn forget(app: &AppHandle, label: &str) {
    let removed = registry(app).remove(label).is_some();
    if removed {
        notify_cursor_wake();
    }
}

/// Drop every edge window whose label starts with `prefix`.
pub fn forget_prefix(app: &AppHandle, prefix: &str) {
    let removed = {
        let mut windows = registry(app);
        let before = windows.len();
        windows.retain(|label, _| !label.starts_with(prefix));
        windows.len() != before
    };
    if removed {
        notify_cursor_wake();
    }
}

/// A window reported a new display scale. Returns false when it is not an edge
/// window. Edge windows are aligned right away and docked again by the watcher:
/// tao resizes them to keep their logical size, which moves them off the corner.
pub fn scale_changed(app: &AppHandle, label: &str, scale: f64) -> bool {
    if !is_edge(app, label) {
        return false;
    }
    if let Some(window) = app.get_webview_window(label) {
        align_webview_scale(&window, scale);
    }
    notify_scale_changed();
    true
}

/// First appearance of an edge window, or its return after being hidden:
/// docked, unzoomed, click-through everywhere, on the display's scale and on
/// screen without taking focus.
fn reveal_docked(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
) -> Result<(), String> {
    let (_, scale) = dock_at_primary_display(window, logical_width)?;
    change_without_activation(window, |window| {
        // WebView2 remembers page zoom per origin, shared by every plugin
        // window. An edge window is placed in logical pixels, so it starts
        // unzoomed and keeps hotkey zooming off.
        window.set_zoom(1.0).map_err(|error| error.to_string())?;
        // The window spans the whole work-area height. Until the plugin says
        // where it is interactive, nothing in it may swallow a click. This is
        // already inside `change_without_activation`.
        crate::window::apply_click_through(window, true).map_err(|error| error.to_string())?;
        window.show().map_err(|error| error.to_string())
    })?;
    // From here the window passes clicks through whatever the cursor loop last
    // decided, so what it remembers about this window starts over.
    if let Some(entry) = registry(app).get_mut(window.label()) {
        entry.established = Established::default();
    }
    notify_cursor_wake();
    align_webview_scale(window, scale);
    Ok(())
}

/// Finish creating an edge window: track it and put it on screen. On failure
/// the window is no longer tracked and the caller must destroy it.
pub fn launch(app: &AppHandle, window: &WebviewWindow, logical_width: f64) -> Result<(), String> {
    register(app, window, logical_width);
    let shown = reveal_docked(app, window, logical_width);
    if shown.is_err() {
        forget(app, window.label());
    }
    shown
}

/// Bring an existing edge window forward. On screen it is only docked again;
/// hidden, it is revealed the way it first appeared. It is never focused.
pub fn reopen(window: &WebviewWindow, logical_width: f64) -> Result<(), String> {
    if window.is_visible().map_err(|error| error.to_string())? {
        return dock(window, logical_width).map(|_| ());
    }
    reveal_docked(window.app_handle(), window, logical_width)
}

/// Make an edge window pass clicks through to what is behind it, or take them
/// itself. Like every flag change on an edge window, it has to leave the
/// keyboard focus where it is.
fn set_click_through(window: &WebviewWindow, enabled: bool) -> Result<(), String> {
    change_without_activation(window, |window| {
        crate::window::apply_click_through(window, enabled)
    })
    .map_err(|error| error.to_string())
}

/// 贴边窗口的渲染进程崩溃时立刻恢复整窗鼠标穿透并清空已上报区域，
/// 防止错误页在重载完成前拦住用户的桌面点击。
pub fn reset_to_click_through(app: &AppHandle, label: &str) {
    let was_edge = {
        let mut windows = registry(app);
        if let Some(entry) = windows.get_mut(label) {
            entry.regions = None;
            entry.established = Established::default();
            true
        } else {
            false
        }
    };
    if !was_edge {
        return;
    }
    notify_cursor_wake();
    if let Some(window) = app.get_webview_window(label) {
        let _ = set_click_through(&window, true);
    }
}

/// How often the primary display is compared with the layout the edge windows
/// were docked at. Nothing is compared while no edge window exists.
const DISPLAY_POLL: Duration = Duration::from_secs(1);

static WATCHING: AtomicBool = AtomicBool::new(false);
/// Wake-up channel of the watcher; empty while no watcher runs.
static SCALE_CHANGED: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();

fn scale_changed_channel() -> &'static Mutex<Option<Sender<()>>> {
    SCALE_CHANGED.get_or_init(|| Mutex::new(None))
}

fn notify_scale_changed() {
    if let Some(sender) = scale_changed_channel()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().cloned())
    {
        let _ = sender.send(());
    }
}

fn start_watcher(app: &AppHandle) {
    let watcher_app = app.clone();
    let spawned = thread::Builder::new()
        .name("edge-window-display".into())
        .spawn(move || watch_displays(watcher_app));
    if spawned.is_err() {
        WATCHING.store(false, Ordering::Release);
        crate::plugin_host::log_window(app, "edge window display watcher failed to start");
    }
}

/// Dock every edge window again whenever the primary display changes its
/// scale, position, size or work area. Runs only while at least one edge
/// window exists, and wakes up at once when a window reports a new scale.
fn watch_displays(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut slot) = scale_changed_channel().lock() {
        *slot = Some(sender);
    }
    // The windows already on screen were docked at this display.
    let mut docked_at = primary_display(&app).ok().flatten();
    loop {
        let woken = matches!(receiver.recv_timeout(DISPLAY_POLL), Ok(()));
        // A display being reconfigured can be unavailable for a moment: keep
        // the last layout and look again on the next tick.
        let display = primary_display(&app).ok().flatten();
        let changed = display.is_some_and(|display| docked_at != Some(display));
        if changed {
            docked_at = display;
        }
        if woken || changed {
            redock_all(&app);
        }
        let windows = registry(&app);
        if windows.is_empty() {
            // Still holding the registry lock: a window registered after this
            // point sees the watcher as stopped and starts a new one.
            if let Ok(mut slot) = scale_changed_channel().lock() {
                *slot = None;
            }
            WATCHING.store(false, Ordering::Release);
            return;
        }
    }
}

fn redock_all(app: &AppHandle) {
    let windows: Vec<(String, f64, u64)> = registry(app)
        .iter()
        .map(|(label, window)| (label.clone(), window.logical_width, window.generation))
        .collect();
    for (label, logical_width, generation) in windows {
        match app.get_webview_window(&label) {
            Some(window) => {
                if let Err(error) = dock(&window, logical_width) {
                    crate::plugin_host::log_window(
                        app,
                        &format!("window {label} could not be docked again: {error}"),
                    );
                }
            }
            // Gone without a Destroyed event: stop tracking it, unless it is
            // only the placeholder reserved while its WebView is being built.
            // The generation check keeps an old snapshot from removing a new
            // window that has since reused the label.
            None => {
                let mut windows = registry(app);
                if windows.get(&label).map_or(false, |window| {
                    window.attached && window.generation == generation
                }) {
                    windows.remove(&label);
                }
            }
        }
    }
}

/// Serialize `window.setRegions` calls for one edge window. The guard is taken
/// before the call enters the blocking pool, so a later call cannot overtake an
/// earlier one and leave the older regions installed.
pub async fn region_call_guard(window: &WebviewWindow) -> Option<impl Send> {
    let lock = {
        let windows = registry(window.app_handle());
        windows
            .get(window.label())
            .map(|entry| entry.region_calls.clone())
    };
    match lock {
        Some(lock) => Some(lock.lock_owned().await),
        None => None,
    }
}

/// Whether the cursor loop still has work for this window. Empty reported
/// lists need one last pass when they clear a hover zone or turn click-through
/// back on; after that there is nothing to poll.
fn needs_cursor(window: &EdgeWindow) -> bool {
    window
        .regions
        .as_ref()
        .is_some_and(|regions| !regions.hover.is_empty())
        || wants_fast_cursor_poll(window)
}

/// Whether this window still needs the fast cursor poll: it has interactive
/// regions to honor, the cursor is inside one of its hover zones, or it is
/// currently taking clicks.
fn wants_fast_cursor_poll(window: &EdgeWindow) -> bool {
    window
        .regions
        .as_ref()
        .is_some_and(|regions| !regions.interactive.is_empty())
        || !window.established.inside.is_empty()
        || !window.established.click_through
}

/// How long the cursor loop should wait before its next look at the edge
/// windows. `None` when no window needs watching. Windows that are only
/// guarding hover zones while passing clicks through can idle; any interactive
/// region, entered hover zone or accepted click needs the fast poll.
fn cursor_poll_interval<'a>(
    windows: impl IntoIterator<Item = &'a EdgeWindow>,
) -> Option<Duration> {
    let mut watching = false;
    for window in windows {
        if !needs_cursor(window) {
            continue;
        }
        watching = true;
        if wants_fast_cursor_poll(window) {
            return Some(CURSOR_POLL);
        }
    }
    watching.then_some(CURSOR_IDLE_POLL)
}

/// `window.setRegions`: replace the regions of the calling window. The page
/// gives the rectangles in its own logical pixels, counted from its top-left
/// corner; one call replaces everything reported before. Only an edge window
/// may report regions.
pub fn set_regions(window: &WebviewWindow, params: Option<&Value>) -> Result<(), String> {
    let app = window.app_handle();
    let label = window.label();
    let regions = edge_regions::regions_for(is_edge(app, label), params)?;
    let start = {
        let mut windows = registry(app);
        // Looked up again under the lock: the window may have gone since `is_edge`.
        let Some(entry) = windows.get_mut(label) else {
            return Err(edge_regions::NOT_AN_EDGE_WINDOW.into());
        };
        entry.regions = Some(regions);
        // Read while the registry is locked: the cursor loop decides whether to
        // stop under the same lock, so it cannot miss these regions.
        if !windows.values().any(needs_cursor) {
            // Nothing to watch. Wake a running loop so it stops promptly; if
            // not, do not start an empty one.
            notify_cursor_wake();
            return Ok(());
        }
        let start = !POLLING.swap(true, Ordering::AcqRel);
        if !start {
            // An idle loop may be sleeping on the long interval: wake it so a
            // newly reported interactive region switches back to fast polling
            // immediately instead of waiting for the next idle tick.
            notify_cursor_wake();
        }
        start
    };
    if start {
        start_cursor_watcher(app);
    }
    Ok(())
}

/// How often the cursor is looked at while an edge window needs the fast
/// response: it has interactive regions, the cursor is inside a hover zone, or
/// clicks are not passing through. About thirty times a second: a click that
/// comes to rest on an interactive region is honored within a few dozen
/// milliseconds, and the loop is too short to show in the task manager.
const CURSOR_POLL: Duration = Duration::from_millis(33);

/// How often the cursor is looked at while every watched edge window is only
/// guarding hover zones and passing clicks through (hidden-to-the-edge idle).
const CURSOR_IDLE_POLL: Duration = Duration::from_millis(120);

static POLLING: AtomicBool = AtomicBool::new(false);

/// Wake-up channel of the cursor watcher; empty while no cursor watcher runs.
static CURSOR_WAKE: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();

fn cursor_wake_channel() -> &'static Mutex<Option<Sender<()>>> {
    CURSOR_WAKE.get_or_init(|| Mutex::new(None))
}

fn notify_cursor_wake() {
    if let Some(sender) = cursor_wake_channel()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().cloned())
    {
        let _ = sender.send(());
    }
}

/// Start following the cursor for the edge windows that reported regions.
/// Nothing runs while none has, so an idle desktop has no cursor loop at all.
fn start_cursor_watcher(app: &AppHandle) {
    #[cfg(windows)]
    {
        let (sender, receiver) = mpsc::channel();
        match cursor_wake_channel().lock() {
            Ok(mut slot) => *slot = Some(sender),
            Err(_) => {
                POLLING.store(false, Ordering::Release);
                crate::plugin_host::log_window(
                    app,
                    "edge window cursor watcher wake channel unavailable",
                );
                return;
            }
        }
        let watcher_app = app.clone();
        let spawned = thread::Builder::new()
            .name("edge-window-cursor".into())
            .spawn(move || watch_cursor(watcher_app, receiver));
        if spawned.is_err() {
            if let Ok(mut slot) = cursor_wake_channel().lock() {
                *slot = None;
            }
            POLLING.store(false, Ordering::Release);
            crate::plugin_host::log_window(app, "edge window cursor watcher failed to start");
        }
    }
    #[cfg(not(windows))]
    {
        // Nothing can be followed off Windows (see `cursor_sample`). The
        // window keeps passing clicks through; the next report tries again.
        let _ = app;
        POLLING.store(false, Ordering::Release);
    }
}

/// One change the cursor loop decided on, for one specific edge window. The
/// window handle is kept in the action: looking it up again by label could hit
/// a new window that replaced the old one under the same label.
#[cfg(windows)]
enum Action {
    ClickThrough(WebviewWindow, bool),
    Hover(WebviewWindow, HoverChange),
}

/// Bring every edge window that has reported regions in line with where the
/// cursor is. Returns how long the loop should sleep before its next pass, or
/// `None` once there is none left: the loop then stops until a window reports
/// regions again.
#[cfg(windows)]
fn follow_cursor(app: &AppHandle) -> Option<Duration> {
    let (actions, next_poll) = {
        let mut windows = registry(app);
        // Still holding the registry lock: a window that reports regions after
        // this point sees the loop as stopped and starts a new one.
        let Some(interval) = cursor_poll_interval(windows.values()) else {
            // Clear the wake sender under the same lock that stopped the loop,
            // so a new loop started right after cannot lose its sender.
            if let Ok(mut slot) = cursor_wake_channel().lock() {
                *slot = None;
            }
            POLLING.store(false, Ordering::Release);
            return None;
        };
        // The cursor cannot be read on every desktop (a locked screen, for
        // one). Keep what was last decided and look again later.
        let Some(sample) = cursor_sample() else {
            return Some(interval);
        };
        let mut actions = Vec::new();
        for (label, window) in windows.iter_mut() {
            let Some(regions) = &window.regions else {
                continue;
            };
            // Keep the exact window object in any action below. A window that
            // closed and was replaced under the same label must not receive
            // the old window's state or hover events.
            let Some(handle) = app.get_webview_window(label) else {
                continue;
            };
            // A window being destroyed cannot be measured; it is forgotten
            // when the Destroyed event arrives.
            let Some(frame) = window_frame(window.hwnd) else {
                continue;
            };
            let (established, changes) = edge_regions::resolve(
                regions,
                sample.cursor,
                frame,
                sample.button_down,
                &window.established,
            );
            if established.click_through != window.established.click_through {
                actions.push(Action::ClickThrough(handle.clone(), established.click_through));
            }
            for change in changes {
                actions.push(Action::Hover(handle.clone(), change));
            }
            window.established = established;
        }
        // Pick the next wait from the state this pass just established, so a
        // cursor that entered a hover zone switches back to the fast poll at
        // once and one that left it relaxes to the idle poll. When this pass
        // cleared everything, wait one short tick before the next pass notices
        // and stops the loop.
        let next_poll = cursor_poll_interval(windows.values()).unwrap_or(CURSOR_POLL);
        (actions, next_poll)
    };
    // The changes hand work to the main thread, so they are made without the
    // registry lock.
    for action in actions {
        carry_out(app, action);
    }
    Some(next_poll)
}

/// Wait for the next cursor pass, waking early when a window's state changes,
/// then follow the cursor and wait for the interval that pass decided on.
/// Returns `None` once no window needs watching. Kept independent of the app
/// handle so tests can drive the loop directly.
#[cfg_attr(not(windows), allow(dead_code))]
fn run_cursor_watcher(
    receiver: &mpsc::Receiver<()>,
    mut interval: Duration,
    mut follow: impl FnMut() -> Option<Duration>,
) {
    loop {
        match receiver.recv_timeout(interval) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        match follow() {
            Some(next) => interval = next,
            None => return,
        }
    }
}

/// Runs while at least one edge window has reported regions.
#[cfg(windows)]
fn watch_cursor(app: AppHandle, receiver: mpsc::Receiver<()>) {
    run_cursor_watcher(&receiver, CURSOR_POLL, || follow_cursor(&app));
}

/// Make one decided change happen on the exact window the cursor loop looked
/// at. If that window has since closed, the call fails or is a no-op; it never
/// reaches a newer window that happens to reuse the label.
#[cfg(windows)]
fn carry_out(app: &AppHandle, action: Action) {
    let (window, carried_out) = match action {
        Action::ClickThrough(window, enabled) => {
            let carried_out = set_click_through(&window, enabled);
            (window, carried_out)
        }
        Action::Hover(window, change) => {
            let carried_out = announce_hover(&window, &change);
            (window, carried_out)
        }
    };
    if let Err(error) = carried_out {
        crate::plugin_host::log_window(
            app,
            &format!("edge window {}: {error}", window.label()),
        );
    }
}

/// Deliver one hover event to a page.
#[cfg(windows)]
fn announce_hover(window: &WebviewWindow, change: &HoverChange) -> Result<(), String> {
    window
        .eval(edge_regions::hover_script(change)?)
        .map_err(|error| error.to_string())
}

/// Where the cursor is, and whether the left mouse button is being held.
#[cfg(windows)]
struct CursorSample {
    cursor: edge_regions::Cursor,
    button_down: bool,
}

/// Ask the system directly, so the loop never waits for the main thread.
/// `None` when the cursor cannot be read right now.
#[cfg(windows)]
fn cursor_sample() -> Option<CursorSample> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point).ok()?;
        // The high bit says the button is down right now.
        let held = GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000 != 0;
        Some(CursorSample {
            cursor: edge_regions::Cursor {
                x: point.x,
                y: point.y,
            },
            button_down: held,
        })
    }
}

/// Where an edge window sits on the desktop and at what scale, asked of the
/// system directly for the same reason.
#[cfg(windows)]
fn window_frame(hwnd: isize) -> Option<edge_regions::WindowFrame> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, USER_DEFAULT_SCREEN_DPI};

    let hwnd = HWND(hwnd as *mut _);
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).ok()?;
        // The page is drawn at the window's own scale: the webview is kept on
        // it (`align_webview_scale`). An invalid window reads as 0.
        let dpi = GetDpiForWindow(hwnd);
        edge_regions::WindowFrame::new(
            rect.left,
            rect.top,
            f64::from(dpi) / f64::from(USER_DEFAULT_SCREEN_DPI),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn area(x: i32, y: i32, width: u32, height: u32) -> PhysicalBounds {
        PhysicalBounds {
            x,
            y,
            width,
            height,
        }
    }

    fn at(place: EdgePlacement) -> (i32, i32, u32, u32) {
        (place.x, place.y, place.width, place.height)
    }

    #[test]
    fn docks_to_the_top_right_corner_of_the_work_area() {
        // 1080p，底部任务栏占 40px，缩放 100%。
        assert_eq!(
            at(edge_placement(area(0, 0, 1920, 1040), 1.0, 480.0)),
            (1920 - 480, 0, 480, 1040)
        );
    }

    #[test]
    fn width_follows_the_scale_and_height_spans_the_work_area() {
        // 150%：480 逻辑像素 = 720 物理像素。
        assert_eq!(
            at(edge_placement(area(0, 0, 1920, 1040), 1.5, 480.0)),
            (1920 - 720, 0, 720, 1040)
        );
        // 125%：600 物理像素。
        assert_eq!(
            at(edge_placement(area(0, 0, 2560, 1400), 1.25, 480.0)),
            (2560 - 600, 0, 600, 1400)
        );
        // 175% 下的零头四舍五入：301 × 1.75 = 526.75 → 527。
        assert_eq!(
            edge_placement(area(0, 0, 1920, 1040), 1.75, 301.0).width,
            527
        );
    }

    #[test]
    fn follows_an_offset_or_resized_work_area() {
        // 任务栏在顶部：整个工作区下移，窗口从工作区顶边开始。
        assert_eq!(
            at(edge_placement(area(0, 40, 1920, 1040), 1.0, 480.0)),
            (1920 - 480, 40, 480, 1040)
        );
        // 主显示器在负坐标区域。
        assert_eq!(
            at(edge_placement(area(-1920, 0, 1920, 1040), 1.0, 480.0)),
            (-480, 0, 480, 1040)
        );
        // 分辨率变小：贴到新的右上角并跟着变矮，而不是留在旧位置。
        assert_eq!(
            at(edge_placement(area(0, 0, 1280, 720), 1.0, 480.0)),
            (1280 - 480, 0, 480, 720)
        );
    }

    #[test]
    fn stays_inside_the_work_area_and_survives_bad_numbers() {
        // 清单宽度超过工作区：占满工作区宽度，不伸到屏幕外。
        assert_eq!(
            at(edge_placement(area(0, 0, 800, 600), 2.0, 480.0)),
            (0, 0, 800, 600)
        );
        // 非法的缩放或宽度不会 panic，也不会得到 0 宽的窗口。
        assert_eq!(
            at(edge_placement(area(10, 20, 800, 600), 0.0, 480.0)),
            (809, 20, 1, 600)
        );
        assert_eq!(
            at(edge_placement(area(10, 20, 800, 600), 1.0, f64::NAN)),
            (809, 20, 1, 600)
        );
        assert_eq!(
            at(edge_placement(area(10, 20, 0, 0), 1.0, 480.0)),
            (10, 20, 1, 0)
        );
    }

    #[test]
    fn cursor_loop_stops_once_empty_regions_have_no_pending_state() {
        let mut window = EdgeWindow::new(480.0);
        // 从没上报过，或上报的两组都是空的：不需要轮询。
        assert!(!needs_cursor(&window));
        window.regions = Some(Regions::default());
        assert!(!needs_cursor(&window));

        // 只要还有矩形就要轮询。
        window.regions = Some(Regions {
            interactive: vec![edge_regions::Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            }],
            hover: Vec::new(),
        });
        assert!(needs_cursor(&window));
        window.regions = Some(Regions {
            interactive: Vec::new(),
            hover: vec![edge_regions::HoverZone {
                id: None,
                rect: edge_regions::Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
            }],
        });
        assert!(needs_cursor(&window));

        // 清空区域后若还有「要派发的离开」或「要恢复的穿透」，再轮询一轮；
        // 这些状态处理完就停止。
        window.regions = Some(Regions::default());
        window.established.click_through = false;
        assert!(needs_cursor(&window));
        window.established.click_through = true;
        window.established.inside.push(edge_regions::ZoneKey::Anonymous(0));
        assert!(needs_cursor(&window));
        window.established.inside.clear();
        assert!(!needs_cursor(&window));
    }

    fn rect() -> edge_regions::Rect {
        edge_regions::Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        }
    }

    fn hover_zone() -> edge_regions::HoverZone {
        edge_regions::HoverZone {
            id: Some("corner".into()),
            rect: rect(),
        }
    }

    fn hover_only() -> Regions {
        Regions {
            interactive: Vec::new(),
            hover: vec![hover_zone()],
        }
    }

    fn interactive_only() -> Regions {
        Regions {
            interactive: vec![rect()],
            hover: Vec::new(),
        }
    }

    fn idle_hover_window() -> EdgeWindow {
        let mut window = EdgeWindow::new(480.0);
        window.regions = Some(hover_only());
        window
    }

    fn poll_for(window: &EdgeWindow) -> Option<Duration> {
        cursor_poll_interval([window])
    }

    #[test]
    fn cursor_poll_uses_the_two_documented_intervals() {
        assert_eq!(CURSOR_POLL, Duration::from_millis(33));
        assert_eq!(CURSOR_IDLE_POLL, Duration::from_millis(120));
    }

    #[test]
    fn cursor_poll_is_idle_while_only_hover_zones_guard_click_through_windows() {
        // 贴边窗口隐藏到顶边：只剩悬停热区，光标不在里面，且保持点击穿透。
        let window = idle_hover_window();
        assert_eq!(poll_for(&window), Some(Duration::from_millis(120)));

        // 其他没有区域的窗口不参与判定；多个都在守候时仍是低频。
        let untouched = EdgeWindow::new(480.0);
        let mut cleared = EdgeWindow::new(480.0);
        cleared.regions = Some(Regions::default());
        let second = idle_hover_window();
        assert_eq!(
            cursor_poll_interval([&window, &untouched, &cleared, &second]),
            Some(Duration::from_millis(120))
        );
    }

    #[test]
    fn cursor_poll_returns_to_fast_while_the_cursor_is_inside_a_hover_zone() {
        let mut window = idle_hover_window();
        // 光标进入任意悬停热区：即使仍然点击穿透也要立刻恢复高频。
        window
            .established
            .inside
            .push(edge_regions::ZoneKey::Named("corner".into()));
        assert_eq!(poll_for(&window), Some(Duration::from_millis(33)));

        // 匿名热区同样算进入。
        window.established.inside = vec![edge_regions::ZoneKey::Anonymous(0)];
        assert_eq!(poll_for(&window), Some(Duration::from_millis(33)));

        // 离开热区后回到低频守候。
        window.established.inside.clear();
        assert_eq!(poll_for(&window), Some(Duration::from_millis(120)));
    }

    #[test]
    fn cursor_poll_is_fast_when_any_window_reports_an_interactive_region() {
        // 只要存在非空交互区域，无论光标当前在哪、是否穿透，都用高频。
        let mut window = EdgeWindow::new(480.0);
        window.regions = Some(interactive_only());
        assert!(window.established.click_through);
        assert_eq!(poll_for(&window), Some(Duration::from_millis(33)));

        window.regions = Some(Regions {
            interactive: vec![rect()],
            hover: vec![hover_zone()],
        });
        assert_eq!(poll_for(&window), Some(Duration::from_millis(33)));

        // 多个窗口里只要有一个带交互区域，整体就是高频。
        let guard = idle_hover_window();
        assert_eq!(
            cursor_poll_interval([&guard, &window]),
            Some(Duration::from_millis(33))
        );
    }

    #[test]
    fn cursor_poll_is_fast_while_a_window_is_taking_clicks_or_has_pending_state() {
        // 点击穿透关闭（正在承接点击/拖拽）时必须高频。
        let mut taking_clicks = idle_hover_window();
        taking_clicks.established.click_through = false;
        assert_eq!(poll_for(&taking_clicks), Some(Duration::from_millis(33)));

        // 区域被清空但仍有待派发的离开/待恢复的穿透，也是高频。
        let mut pending_leave = EdgeWindow::new(480.0);
        pending_leave.regions = Some(Regions::default());
        pending_leave
            .established
            .inside
            .push(edge_regions::ZoneKey::Anonymous(0));
        assert_eq!(poll_for(&pending_leave), Some(Duration::from_millis(33)));

        let mut pending_restore = EdgeWindow::new(480.0);
        pending_restore.regions = Some(Regions::default());
        pending_restore.established.click_through = false;
        assert_eq!(poll_for(&pending_restore), Some(Duration::from_millis(33)));

        // 即使窗口从没上报过区域，只要还欠一次恢复穿透，也要继续看。
        let mut never_reported = EdgeWindow::new(480.0);
        never_reported.established.click_through = false;
        assert_eq!(poll_for(&never_reported), Some(Duration::from_millis(33)));
    }

    #[test]
    fn cursor_poll_stops_once_all_windows_are_cleared() {
        // 空集合、没上报过、或上报为空且没有待处理状态：没有监视需求。
        assert_eq!(
            cursor_poll_interval(std::iter::empty::<&EdgeWindow>()),
            None
        );
        let untouched = EdgeWindow::new(480.0);
        assert_eq!(poll_for(&untouched), None);
        let mut cleared = EdgeWindow::new(480.0);
        cleared.regions = Some(Regions::default());
        assert_eq!(poll_for(&cleared), None);
        assert_eq!(cursor_poll_interval([&untouched, &cleared]), None);

        // 守候中的窗口清空悬停热区并恢复穿透后，窗口集合不再需要轮询。
        let mut window = idle_hover_window();
        window.regions = Some(Regions::default());
        window.established = Established::default();
        assert_eq!(poll_for(&window), None);
    }

    #[test]
    fn cursor_watcher_wakes_early_instead_of_waiting_out_its_interval() {
        let (sender, receiver) = mpsc::channel();
        let (called_tx, called_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_cursor_watcher(&receiver, Duration::from_secs(1), || {
                let _ = called_tx.send(Instant::now());
                None
            });
        });
        thread::sleep(Duration::from_millis(20));
        let sent = Instant::now();
        sender.send(()).unwrap();
        let called_at = called_rx
            .recv_timeout(Duration::from_millis(300))
            .expect("state changes must wake the cursor loop before its wait elapses");
        assert!(
            called_at.duration_since(sent) < Duration::from_millis(200),
            "wake-up took {:?}",
            called_at.duration_since(sent)
        );
        handle.join().unwrap();
    }
}
