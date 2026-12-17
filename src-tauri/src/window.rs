// 窗口与托盘实现：托盘菜单、窗口位置持久化、鼠标穿透。
// 把窗口细节集中一处，便于做拖动与穿透的专项测试。

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::commands::WindowPosition;
use crate::surface::{self, PetSurfaceState, PhysicalBounds, SurfaceLayout, SurfaceMode};

/// 应用数据目录下的窗口位置文件。
pub fn position_file<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("window_position.json")
}

/// 应用数据目录下的壳层配置文件。
pub fn config_file<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("settings.json")
}

fn compact_bounds<R: Runtime>(window: &WebviewWindow<R>) -> Result<PhysicalBounds, String> {
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    Ok(PhysicalBounds {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
    })
}

fn work_area<R: Runtime>(
    window: &WebviewWindow<R>,
    pet: PhysicalBounds,
) -> Result<PhysicalBounds, String> {
    let monitor = window
        .monitor_from_point(
            f64::from(pet.x) + f64::from(pet.width) / 2.0,
            f64::from(pet.y) + f64::from(pet.height) / 2.0,
        )
        .map_err(|e| e.to_string())?
        .or(window.current_monitor().map_err(|e| e.to_string())?)
        .or(window.primary_monitor().map_err(|e| e.to_string())?)
        .ok_or("no monitor available for pet surface")?;
    let area = monitor.work_area();
    Ok(PhysicalBounds {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
    })
}

/// Startup always restores a compact physical position, even if the last run
/// exited with a menu/panel open. Old {x,y} files remain compatible.
pub fn restore_pet_position<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window("pet") else {
        return;
    };
    let _ = window.set_size(tauri::LogicalSize::new(128.0, 128.0));
    let mut restored = false;
    if let Ok(text) = fs::read_to_string(position_file(app)) {
        if let Ok(pos) = serde_json::from_str::<WindowPosition>(&text) {
            let _ = window.set_position(tauri::Position::Physical(pos.into()));
            restored = true;
        }
    }
    if !restored {
        // 首次启动没有位置存档时，在仍处于隐藏态时居中，避免窗口在居中与目标位之间闪跳。
        let _ = window.center();
    }
    if let Ok(mut bounds) = compact_bounds(&window) {
        if let Ok(area) = work_area(&window, bounds) {
            bounds = surface::clamp_compact(bounds, area);
            let _ = window.set_position(tauri::PhysicalPosition::new(bounds.x, bounds.y));
        }
        if let Ok(mut state) = app.state::<PetSurfaceState>().0.lock() {
            state.mode = SurfaceMode::Pet;
            state.compact = Some(bounds);
        }
    }
}

/// Read actual physical coordinates rather than trusting an old frontend that
/// may have divided its supplied pos by DPI. Expanded positions are never saved.
pub fn pet_position<R: Runtime>(app: &AppHandle<R>) -> Result<WindowPosition, String> {
    let window = app
        .get_webview_window("pet")
        .ok_or("pet window is unavailable")?;
    let state = app.state::<PetSurfaceState>();
    let mut state = state
        .0
        .lock()
        .map_err(|_| "pet surface state is unavailable")?;
    if state.mode == SurfaceMode::Pet {
        state.compact = Some(compact_bounds(&window)?);
    }
    let pet = state.compact.ok_or("compact pet position is unavailable")?;
    Ok(WindowPosition { x: pet.x, y: pet.y })
}

pub fn persist_pet_position<R: Runtime>(
    app: &AppHandle<R>,
    pos: WindowPosition,
) -> Result<(), String> {
    let path = position_file(app);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&pos).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn set_pet_surface<R: Runtime>(
    app: &AppHandle<R>,
    mode: &str,
    extra_rows: usize,
) -> Result<SurfaceLayout, String> {
    let mode = SurfaceMode::parse(mode)?;
    let window = app
        .get_webview_window("pet")
        .ok_or("pet window is unavailable")?;
    let state = app.state::<PetSurfaceState>();
    // All callers serialize transitions; no window movement callback takes this
    // lock, so resize-generated movement can never overwrite the compact bounds.
    let mut state = state
        .0
        .lock()
        .map_err(|_| "pet surface state is unavailable")?;
    let before = compact_bounds(&window)?;
    if state.mode == SurfaceMode::Pet {
        state.compact = Some(before);
    }
    // 窗口尺寸要变了，拖动起点随之失效；进行中的拖动在这里结束。
    state.drag = None;
    let pet = state.compact.ok_or("compact pet position is unavailable")?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err("invalid pet window scale factor".into());
    }
    let area = work_area(&window, pet)?;
    let target = surface::placement(mode, pet, scale, area, extra_rows);
    // Commit the compact anchor before changing geometry, so a filesystem
    // failure cannot leave the frontend believing an applied resize failed.
    persist_pet_position(app, WindowPosition { x: pet.x, y: pet.y })?;
    let apply = || -> tauri::Result<()> {
        // Tauri's Size::Logical handles DPI; desktop coordinates stay physical.
        window.set_size(tauri::LogicalSize::new(
            target.layout.width,
            target.layout.height,
        ))?;
        window.set_position(tauri::PhysicalPosition::new(target.x, target.y))?;
        Ok(())
    };
    if let Err(error) = apply() {
        let _ = window.set_size(tauri::PhysicalSize::new(before.width, before.height));
        let _ = window.set_position(tauri::PhysicalPosition::new(before.x, before.y));
        return Err(error.to_string());
    }
    state.mode = mode;
    Ok(target.layout)
}

/// 拖动起点：紧凑宠物窗口当前的物理左上角，以及换算前端逻辑位移用的缩放比。
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOrigin {
    pub x: i32,
    pub y: i32,
    pub scale_factor: f64,
}

fn pet_window<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, String> {
    app.get_webview_window("pet")
        .ok_or_else(|| "pet window is unavailable".to_string())
}

/// 任何状态下都能拖。展开时拖动的是整个放大窗口；紧凑宠物的位置按同样位移跟着走，
/// 收起时宠物落在拖到的位置，展开位置本身永远不会被当成宠物位置保存。
pub fn begin_pet_drag<R: Runtime>(app: &AppHandle<R>) -> Result<DragOrigin, String> {
    let window = pet_window(app)?;
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let scale_factor = window.scale_factor().map_err(|e| e.to_string())?;
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return Err("invalid pet window scale factor".into());
    }
    let state = app.state::<PetSurfaceState>();
    let mut state = state
        .0
        .lock()
        .map_err(|_| "pet surface state is unavailable")?;
    if state.mode == SurfaceMode::Pet {
        state.compact = Some(compact_bounds(&window)?);
    }
    let compact = state.compact.ok_or("compact pet position is unavailable")?;
    state.drag = Some(surface::DragAnchor {
        window_x: pos.x,
        window_y: pos.y,
        compact,
    });
    Ok(DragOrigin {
        x: pos.x,
        y: pos.y,
        scale_factor,
    })
}

pub fn move_pet_drag<R: Runtime>(app: &AppHandle<R>, pos: WindowPosition) -> Result<(), String> {
    let window = pet_window(app)?;
    let state = app.state::<PetSurfaceState>();
    let mut state = state
        .0
        .lock()
        .map_err(|_| "pet surface state is unavailable")?;
    let anchor = state.drag.ok_or("drag has not begun")?;
    window
        .set_position(tauri::PhysicalPosition::new(pos.x, pos.y))
        .map_err(|e| e.to_string())?;
    state.compact = Some(anchor.compact_at(pos.x, pos.y));
    Ok(())
}

/// 松手后按窗口真实位置推算并保存紧凑宠物位置，而不是信任前端算出的坐标。
pub fn end_pet_drag<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let window = pet_window(app)?;
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let compact = {
        let state = app.state::<PetSurfaceState>();
        let mut state = state
            .0
            .lock()
            .map_err(|_| "pet surface state is unavailable")?;
        let anchor = state.drag.take().ok_or("drag has not begun")?;
        let compact = if state.mode == SurfaceMode::Pet {
            compact_bounds(&window)?
        } else {
            anchor.compact_at(pos.x, pos.y)
        };
        state.compact = Some(compact);
        compact
    };
    persist_pet_position(
        app,
        WindowPosition {
            x: compact.x,
            y: compact.y,
        },
    )
}

/// 切换宠物窗口鼠标穿透。只改光标事件，不改置顶状态。
pub fn apply_click_through<R: Runtime>(
    window: &WebviewWindow<R>,
    enabled: bool,
) -> tauri::Result<()> {
    window.set_ignore_cursor_events(enabled)
}

/// 初始化系统托盘：固定项「显示/隐藏」「锁定位置(穿透)」「退出」。
pub fn init_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "toggle_pet", "显示/隐藏桌宠", true, None::<&str>)?;
    let lock = MenuItem::with_id(
        app,
        "toggle_lock",
        "锁定位置（鼠标穿透）",
        true,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &lock, &sep, &quit])?;

    let icon = tauri::include_image!("icons/icon.png");

    TrayIconBuilder::with_id("pet-tray")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "toggle_pet" => {
                if let Some(window) = app.get_webview_window("pet") {
                    let _ = if window.is_visible().unwrap_or(false) {
                        window.hide()
                    } else {
                        window.show()
                    };
                }
            }
            "toggle_lock" => {
                if let Some(window) = app.get_webview_window("pet") {
                    let state = app.state::<crate::commands::ClickThrough>();
                    let next = !state.0.load(Ordering::Relaxed);
                    state.0.store(next, Ordering::Relaxed);
                    let _ = apply_click_through(&window, next);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(window) = tray.app_handle().get_webview_window("pet") {
                    let _ = if window.is_visible().unwrap_or(false) {
                        window.hide()
                    } else {
                        window.show()
                    };
                }
            }
        })
        .build(app)?;

    Ok(())
}
