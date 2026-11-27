// Tauri 原生命令：只提供受控接口，插件/前端不直接拿窗口句柄。
// P0 需要：鼠标穿透、位置保存/读取、壳层配置读写、退出。

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, WebviewWindow};

use crate::{plugin_host, window};

/// 鼠标穿透开关（与托盘菜单共享）。
pub struct ClickThrough(pub AtomicBool);

impl Default for ClickThrough {
    fn default() -> Self {
        Self(AtomicBool::new(false))
    }
}

/// 窗口位置，序列化到应用数据目录。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowPosition {
    pub x: i32,
    pub y: i32,
}

impl From<WindowPosition> for tauri::PhysicalPosition<i32> {
    fn from(pos: WindowPosition) -> Self {
        tauri::PhysicalPosition::new(pos.x, pos.y)
    }
}

/// 壳层配置：桌宠外观与行为，带版本号便于迁移。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub version: u32,
    pub opacity: f64,
    pub always_on_top: bool,
    pub click_through: bool,
    /// 只禁止拖动；旧配置文件没有这个字段时按未锁定处理。
    #[serde(default)]
    pub lock_position: bool,
    pub show_quips: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            opacity: 1.0,
            always_on_top: true,
            click_through: false,
            lock_position: false,
            show_quips: true,
        }
    }
}

#[tauri::command]
pub fn set_click_through(
    window: WebviewWindow,
    state: State<'_, ClickThrough>,
    enabled: bool,
) -> Result<(), String> {
    state.0.store(enabled, Ordering::Relaxed);
    window::apply_click_through(&window, enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_window_position(app: AppHandle, pos: WindowPosition) -> Result<(), String> {
    // Keep the legacy argument shape, but never persist a stale logical or
    // expanded-window coordinate supplied by the webview.
    let _ = pos;
    let compact = window::pet_position(&app)?;
    window::persist_pet_position(&app, compact)
}

#[tauri::command]
pub fn set_pet_surface(
    app: AppHandle,
    mode: String,
    // 插件贡献的行数。旧前端不传时为 None，浮层保持原尺寸。
    extra_rows: Option<usize>,
) -> Result<crate::surface::SurfaceLayout, String> {
    let layout = window::set_pet_surface(&app, &mode, extra_rows.unwrap_or(0))?;
    plugin_host::reposition_popups(&app);
    Ok(layout)
}

#[tauri::command]
pub fn begin_pet_drag(app: AppHandle) -> Result<window::DragOrigin, String> {
    window::begin_pet_drag(&app)
}

#[tauri::command]
pub fn move_pet_drag(app: AppHandle, position: WindowPosition) -> Result<(), String> {
    window::move_pet_drag(&app, position)?;
    plugin_host::reposition_popups(&app);
    Ok(())
}

#[tauri::command]
pub fn end_pet_drag(app: AppHandle) -> Result<(), String> {
    window::end_pet_drag(&app)?;
    plugin_host::reposition_popups(&app);
    Ok(())
}

#[tauri::command]
pub fn load_window_position(app: AppHandle) -> Result<Option<WindowPosition>, String> {
    let path = window::position_file(&app);
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };
    let pos = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(Some(pos))
}

#[tauri::command]
pub fn get_app_config(app: AppHandle) -> Result<AppConfig, String> {
    let path = window::config_file(&app);
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Ok(AppConfig::default()),
    };
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_app_config(app: AppHandle, config: AppConfig) -> Result<(), String> {
    let path = window::config_file(&app);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

/// 只允许把经过校验的网页地址交给系统默认浏览器。
#[tauri::command]
pub fn open_source_url(url: String) -> Result<(), &'static str> {
    open_source_url_with(&url, |target| {
        tauri_plugin_opener::open_url(target, None::<&str>)
    })
}

fn open_source_url_with<E>(
    raw: &str,
    open: impl FnOnce(&str) -> Result<(), E>,
) -> Result<(), &'static str> {
    const INVALID: &str = "来源链接无效";
    if raw.trim() != raw || raw.chars().any(|c| c.is_control() || c == '\\') {
        return Err(INVALID);
    }

    // 必须在解析前检查：URL 解析器会修复多余斜杠，也会丢弃空的 userinfo。
    let (scheme, rest) = raw.split_once("://").ok_or(INVALID)?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(INVALID);
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(INVALID);
    }
    let url = tauri::Url::parse(raw).map_err(|_| INVALID)?;
    if !url.has_host() {
        return Err(INVALID);
    }
    open(url.as_str()).map_err(|_| "无法打开来源链接")
}

/// 打开（或聚焦）插件面板窗口。plugin_id 通过 URL 参数传给 PanelHost。
/// 插件不直接创建窗口，只通过此受控命令调用。
#[tauri::command]
pub fn open_panel(app: AppHandle, plugin_id: String) -> Result<(), String> {
    use tauri::{Manager, WebviewWindowBuilder};

    if plugin_id.trim().is_empty() {
        return Err("pluginId 不能为空".to_string());
    }
    // 只接受安全标识，避免把任意字符串拼进 URL。
    if !plugin_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("非法 pluginId：{}", plugin_id));
    }

    if let Some(window) = app.get_webview_window("panel") {
        let _ = window.set_focus();
        let _ = window.show();
        return Ok(());
    }

    let url = format!("index.html?window=panel&plugin={}", plugin_id);
    WebviewWindowBuilder::new(&app, "panel", tauri::WebviewUrl::App(url.into()))
        .title("桌面伙伴 · 面板")
        .inner_size(900.0, 640.0)
        .min_inner_size(480.0, 360.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Open the one review window, or bring it back when minimized.
#[tauri::command]
pub async fn open_coach_window(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    if window.label() != "pet" {
        return Err("此入口仅供桌宠使用。".into());
    }
    let unavailable = || "暂时无法打开复盘窗口。".to_string();
    if let Some(coach) = app.get_webview_window("coach") {
        coach.unminimize().map_err(|_| unavailable())?;
        coach.show().map_err(|_| unavailable())?;
        return coach.set_focus().map_err(|_| unavailable());
    }
    WebviewWindowBuilder::new(
        &app,
        "coach",
        WebviewUrl::App("index.html?window=coach".into()),
    )
    .title("AI 协作复盘 · 桌面伙伴")
    .inner_size(960.0, 720.0)
    .min_inner_size(460.0, 500.0)
    .resizable(true)
    .center()
    .build()
    .map_err(|_| unavailable())?;
    Ok(())
}

/// Open the one model-settings window from the pet's Settings popup or the review window.
#[tauri::command]
pub async fn open_settings_window(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    if !matches!(window.label(), "pet" | "coach") {
        return Err("此入口仅供桌宠使用。".into());
    }
    let unavailable = || "暂时无法打开模型设置。".to_string();
    if let Some(settings) = app.get_webview_window("settings") {
        settings.unminimize().map_err(|_| unavailable())?;
        settings.show().map_err(|_| unavailable())?;
        return settings.set_focus().map_err(|_| unavailable());
    }
    WebviewWindowBuilder::new(
        &app,
        "settings",
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("模型设置 · 桌面伙伴")
    .inner_size(560.0, 640.0)
    .min_inner_size(420.0, 480.0)
    .resizable(true)
    .center()
    .build()
    .map_err(|_| unavailable())?;
    Ok(())
}

/// Open the one plugin manager window. Used by the menu command and the
/// `PET_PLUGIN_STORE=1` test hook.
pub fn open_plugins_store(app: &AppHandle) -> Result<(), String> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    let unavailable = || "暂时无法打开插件窗口。".to_string();
    if let Some(plugins) = app.get_webview_window("plugins") {
        plugins.unminimize().map_err(|_| unavailable())?;
        plugins.show().map_err(|_| unavailable())?;
        return plugins.set_focus().map_err(|_| unavailable());
    }
    WebviewWindowBuilder::new(
        app,
        "plugins",
        WebviewUrl::App("index.html?window=plugins".into()),
    )
    .title("插件 · 桌面伙伴")
    .inner_size(880.0, 720.0)
    .min_inner_size(560.0, 460.0)
    .resizable(true)
    .center()
    .build()
    .map_err(|_| unavailable())?;
    Ok(())
}

/// Open the one plugin manager window from the pet menu.
#[tauri::command]
pub async fn open_plugins_window(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if !matches!(window.label(), "pet" | "settings" | "coach") {
        return Err("此入口仅供桌宠使用。".into());
    }
    open_plugins_store(&app)
}

/// 关闭插件面板窗口。
#[tauri::command]
pub fn close_panel(app: AppHandle) -> Result<(), String> {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("panel") {
        window.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_url_delivers_normalized_web_url_once() {
        for (raw, expected) in [
            (
                "HtTpS://EXAMPLE.test:443/old/../a b?q=@home#part",
                "https://example.test/a%20b?q=@home#part",
            ),
            ("http://[::1]:8080", "http://[::1]:8080/"),
        ] {
            let mut delivered = Vec::new();
            open_source_url_with(raw, |url| {
                delivered.push(url.to_owned());
                Ok::<(), ()>(())
            })
            .unwrap();
            assert_eq!(delivered, [expected]);
        }
    }

    #[test]
    fn source_url_rejects_invalid_input_before_opening() {
        for raw in [
            "file:///private",
            "mailto:test@example.test",
            "ftp://example.test/",
            "javascript:alert(1)",
            "data:text/plain,test",
            "custom://example.test/",
            "//example.test",
            "https:example.test",
            "http:/example.test",
            "https:///example.test",
            "https://",
            "https://?query",
            "https://:443/path",
            "https://bad host/",
            "http://[::1",
            "https://example.test:65536/",
            "https://user@example.test/",
            "https://user:secret@example.test/",
            "https://@example.test/",
            "https://:@example.test/",
            " https://example.test/",
            "https://example.test/\n",
            "https://exam\tple.test/",
            "https://example.test/\u{0085}x",
            "https://example.test/path\\segment",
        ] {
            let result = open_source_url_with(raw, |_| -> Result<(), ()> {
                panic!("invalid input reached opener")
            });
            assert_eq!(result, Err("来源链接无效"));
        }
    }

    #[test]
    fn source_url_opener_failure_does_not_expose_url() {
        let result = open_source_url_with("https://example.test/?token=private", |url| {
            Err(format!("failed to open {url}"))
        });
        assert_eq!(result, Err("无法打开来源链接"));
    }

    #[test]
    fn window_position_round_trip() {
        let pos = WindowPosition { x: 120, y: -40 };
        let json = serde_json::to_string(&pos).unwrap();
        assert_eq!(json, r#"{"x":120,"y":-40}"#);
        let back: WindowPosition = serde_json::from_str(&json).unwrap();
        assert_eq!(back, pos);
    }

    #[test]
    fn app_config_default_and_round_trip() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.version, 1);
        assert!(cfg.always_on_top);
        assert!(!cfg.click_through);
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.version, cfg.version);
        assert_eq!(back.opacity, cfg.opacity);
        assert_eq!(back.show_quips, cfg.show_quips);
    }

    #[test]
    fn click_through_toggles_both_ways() {
        let state = ClickThrough::default();
        assert!(!state.0.load(Ordering::Relaxed));
        state.0.store(true, Ordering::Relaxed);
        assert!(state.0.load(Ordering::Relaxed));
        state.0.store(false, Ordering::Relaxed);
        assert!(!state.0.load(Ordering::Relaxed));
    }
}
