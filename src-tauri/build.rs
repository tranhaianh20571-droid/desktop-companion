const COMMANDS: &[&str] = &[
    "set_click_through",
    "set_pet_surface",
    "begin_pet_drag",
    "move_pet_drag",
    "end_pet_drag",
    "noticehub_request",
    "read_task_media",
    "save_window_position",
    "load_window_position",
    "get_app_config",
    "set_app_config",
    "open_source_url",
    "open_plugins_window",
    "open_panel",
    "close_panel",
    "quit_app",
    "plugin_rpc",
    "plugin_open_window",
    "plugin_install_local",
    "plugin_list",
    "plugin_uninstall",
    "plugin_rollback",
    "plugin_store_catalog",
    "plugin_store_install",
];

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes).expect("tauri-build failed");
}
