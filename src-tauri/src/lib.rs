// 桌面伙伴 P0：透明置顶桌宠底座。
// main 进程只做原生能力：透明窗、拖动区、鼠标穿透、系统托盘、窗口位置持久化。
// 业务判断（插件、看板、台词）不在这一层。

mod commands;
mod edge_regions;
mod edge_window;
mod noticehub;
mod plugin_host;
mod plugin_menu;
mod plugin_registry;
mod plugin_sidecar;
mod plugin_signature;
mod plugin_store;
#[cfg(windows)]
mod raster_probe;
mod surface;
mod window;
mod window_recovery;

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use tauri::Manager;

/// WebView2 can leave a plugin window with a black/blank surface after the
/// window is minimized and restored. Track minimized plugin windows and
/// reload the webview once when it comes back.
fn minimized_plugin_windows() -> &'static Mutex<HashSet<String>> {
    static STATE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HashSet::new()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    window_recovery::install_panic_hook();
    if !window_recovery::acquire_single_instance() {
        return;
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("plugin", |ctx, request| {
            plugin_host::protocol(ctx.app_handle(), request)
        })
        .manage(commands::ClickThrough::default())
        .manage(surface::PetSurfaceState::default())
        .manage(edge_window::EdgeWindows::default())
        .manage(plugin_host::PluginState::default())
        .manage(plugin_menu::MenuVisibilityState::default())
        .manage(plugin_sidecar::SidecarState::default())
        .setup(|app| {
            window::init_tray(app.handle())?;
            window::restore_pet_position(app.handle());
            // Record the runtime at startup: a background WebView2 update while
            // the app keeps running breaks new plugin windows (RPC_E_DISCONNECTED).
            plugin_host::log_runtime_version(app.handle());
            // 页面缩放会被 WebView2 按站点持久化；启动时归位，避免上一次误触的缩放把鲸鱼放大裁切。
            // 桌宠以 visible=false 创建，待归位、缩放与故障恢复钩子就绪后再显示，杜绝中屏空白方块闪烁。
            if let Some(pet) = app.get_webview_window("pet") {
                let _ = pet.set_zoom(1.0);
                #[cfg(windows)]
                if let Ok(dpi) = pet.scale_factor() {
                    raster_probe::apply(&pet, dpi);
                }
                window_recovery::attach_pet(&pet);
                let _ = pet.show();
            }
            if let Ok(zip) = std::env::var("PET_PLUGIN_INSTALL_LOCAL") {
                if let Err(error) = plugin_registry::install_local(
                    app.handle(),
                    std::path::Path::new(&zip),
                    "local",
                ) {
                    let _ = std::fs::write(
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("../nh-tmp/p3-install-error.log"),
                        error,
                    );
                }
            }
            plugin_host::open_hello_if_requested(app.handle());
            // Keep integrity hashing, persistent sidecar startup, autostart edge
            // windows, and version GC off the UI thread so the pet window never
            // freezes at startup. `prune_all_versions` still runs strictly after
            // `start_with_pet` finishes loading plugins and crash recovery.
            let startup_app = app.handle().clone();
            if let Err(error) = std::thread::Builder::new()
                .name("plugin-startup".into())
                .spawn(move || {
                    plugin_host::start_with_pet(&startup_app);
                    plugin_registry::prune_all_versions(&startup_app);
                })
            {
                plugin_host::log_window(
                    app.handle(),
                    &format!("plugin startup thread failed to spawn: {error}"),
                );
            }
            plugin_host::open_todo_if_requested(app.handle());
            plugin_host::open_todo_management_if_requested(app.handle());
            if std::env::var("PET_PLUGIN_STORE").ok().as_deref() == Some("1") {
                let _ = commands::open_plugins_store(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label().starts_with("plugin-") {
                if let tauri::WindowEvent::Resized(size) = event {
                    let label = window.label().to_string();
                    let mut minimized = minimized_plugin_windows()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if size.width == 0 || size.height == 0 {
                        minimized.insert(label);
                    } else if minimized.remove(&label) {
                        drop(minimized);
                        if let Some(webview) = window.app_handle().get_webview_window(&label) {
                            let _ = webview.reload();
                        }
                    }
                }
            }
            if let tauri::WindowEvent::Destroyed = event {
                if window.label().starts_with("plugin-") {
                    minimized_plugin_windows()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(window.label());
                    edge_window::forget(window.app_handle(), window.label());
                    if let Some(plugin_id) =
                        plugin_host::forget(window.app_handle(), window.label())
                    {
                        if !plugin_host::has_windows_for_plugin(window.app_handle(), &plugin_id) {
                            plugin_host::restore_menu_visibility_if_hidden(
                                window.app_handle(),
                                &plugin_id,
                            );
                            if !plugin_host::sidecar_persistent(window.app_handle(), &plugin_id) {
                                plugin_sidecar::stop(window.app_handle(), &plugin_id);
                            }
                        }
                    }
                }
                if window.label() == "pet" {
                    plugin_sidecar::stop_all(window.app_handle());
                    window.app_handle().exit(0);
                }
            }
            #[cfg(windows)]
            if let tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
                if window.label() == "pet" {
                    if let Some(pet) = window.app_handle().get_webview_window("pet") {
                        raster_probe::apply(&pet, *scale_factor);
                    }
                } else {
                    edge_window::scale_changed(window.app_handle(), window.label(), *scale_factor);
                }
            }
            #[cfg(not(windows))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            commands::set_click_through,
            commands::set_pet_surface,
            commands::begin_pet_drag,
            commands::move_pet_drag,
            commands::end_pet_drag,
            noticehub::noticehub_request,
            noticehub::read_task_media,
            commands::save_window_position,
            commands::load_window_position,
            commands::get_app_config,
            commands::set_app_config,
            commands::open_source_url,
            commands::open_plugins_window,
            commands::open_panel,
            commands::close_panel,
            commands::quit_app,
            plugin_host::plugin_rpc,
            plugin_host::plugin_open_window,
            plugin_host::plugin_install_local,
            plugin_host::plugin_list,
            plugin_host::plugin_uninstall,
            plugin_host::plugin_rollback,
            plugin_store::plugin_store_catalog,
            plugin_store::plugin_store_install,
        ])
        .build(tauri::generate_context!())
        .expect("桌面伙伴启动失败");
    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            plugin_sidecar::stop_all(app_handle);
            window_recovery::release_single_instance();
        }
    });
}

#[cfg(test)]
mod tests {
    /// Names are assembled from pieces so this test never matches itself when
    /// the boundary gate scans the host source.
    #[test]
    fn host_has_no_review_commands() {
        let build = include_str!("../build.rs");
        let lib = include_str!("lib.rs");
        let removed = [
            "open_".to_string() + "coa" + "ch" + "_window",
            "coa".to_string() + "ch" + "_snapshot",
            "coa".to_string() + "ch" + "_insights",
            "ai_".to_string() + "prepare",
            "ai_".to_string() + "send",
            "ai_".to_string() + "discard",
            "open_".to_string() + "settings" + "_window",
            "get_model_".to_string() + "settings",
            "save_model_".to_string() + "settings",
            "test_model_".to_string() + "connection",
            "list_".to_string() + "templa" + "tes",
            "save_".to_string() + "templa" + "te",
            "delete_".to_string() + "templa" + "te",
            "use_".to_string() + "templa" + "te",
            "export_".to_string() + "templa" + "tes",
            "import_".to_string() + "templa" + "tes",
        ];
        for command in removed {
            assert!(
                !build.contains(&command),
                "build.rs still registers {command}"
            );
            assert!(
                !lib.contains(&command),
                "lib.rs still registers {command}"
            );
        }
    }
}
