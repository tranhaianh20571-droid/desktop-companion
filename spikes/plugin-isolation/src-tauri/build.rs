fn main() {
    let attributes = tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "plugin_rpc",
            "quit_app",
            "get_app_config",
        ]),
    );
    tauri_build::try_build(attributes).expect("tauri-build failed");
}
