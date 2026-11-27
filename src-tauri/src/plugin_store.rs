//! Curated official plugin catalog and one-click install.
//!
//! v1 ships only the todo plugin in the official catalog. The package is
//! embedded at build time; the official catalog never points at a user path
//! or a remote URL. Third-party packages are installed from a local zip and
//! are shown as unverified by the UI.

use crate::plugin_registry::{self, InstalledPlugin, PluginView};
use serde::Serialize;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Manager};

const TODO_ID: &str = "com.desktopcompanion.todo";
const TODO_VERSION: &str = "0.9.58";
const TODO_ZIP: &[u8] = include_bytes!("../resources/todo-real-0.9.58.zip");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub summary: &'static str,
    pub official: bool,
    pub installable: bool,
    pub permissions: Vec<&'static str>,
    pub window_ids: Vec<&'static str>,
}

#[tauri::command]
pub fn plugin_store_catalog() -> Vec<StoreEntry> {
    vec![StoreEntry {
        id: TODO_ID,
        name: "待办",
        version: TODO_VERSION,
        summary: "把本机群务台的通知整理成鲸鱼上方的一列待办卡片，支持拖动真实排序、右键新建/编辑、置顶和可回滚迁移。",
        official: true,
        installable: true,
        permissions: vec!["本机程序（sidecar）", "一列卡片弹层（真实排序）", "管理页（配置可保存）", "本机待办数据"],
        window_ids: vec!["popup", "management"],
    }]
}

fn install_official_at(
    root: &Path,
    plugin_id: &str,
    version: &str,
    bytes: &[u8],
) -> Result<InstalledPlugin, String> {
    if plugin_id != TODO_ID {
        return Err("官方商店没有这个插件。".into());
    }
    let store = root.join("store");
    fs::create_dir_all(&store).map_err(|error| error.to_string())?;
    let zip_path = store.join(format!("{}-{}.zip", plugin_id, version));
    fs::write(&zip_path, bytes).map_err(|error| error.to_string())?;
    let result = plugin_registry::install_local_at(root, &zip_path, "official");
    let _ = fs::remove_file(&zip_path);
    result
}

#[tauri::command]
pub fn plugin_store_install(app: AppHandle, plugin_id: String) -> Result<PluginView, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    crate::plugin_host::prepare_replacement(&app, &plugin_id);
    let installed = install_official_at(&root, &plugin_id, TODO_VERSION, TODO_ZIP)?;
    crate::plugin_host::start_persistent_sidecars(&app);
    Ok(plugin_registry::view(&installed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_embedded_official_todo_from_catalog() {
        let root = tempfile::tempdir().unwrap();
        let installed = install_official_at(root.path(), TODO_ID, TODO_VERSION, TODO_ZIP).unwrap();
        assert_eq!(installed.manifest.id, TODO_ID);
        assert_eq!(installed.manifest.version, TODO_VERSION);
        assert_eq!(installed.current.source, "official");
        assert!(installed.root.join("bin/noticehub_sidecar.py").is_file());
    }

    #[test]
    fn rejects_unknown_official_plugin() {
        let root = tempfile::tempdir().unwrap();
        assert!(install_official_at(root.path(), "com.example.nope", "0.1.0", b"x").is_err());
    }
}
