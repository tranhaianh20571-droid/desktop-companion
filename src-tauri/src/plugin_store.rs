//! Official plugin catalog backed by the drop-in `official/` directory.
//!
//! Each package is a pair: `<name>.zip` and `<name>.sig`, where the signature
//! covers the zip's raw bytes. The directory is scanned on every catalog
//! request, so shipping a new zip + sig does not require rebuilding the host.
//! A missing signature only removes the "official" privilege; local zip
//! installation keeps working.
//!
//! The directory may keep several signed versions of the same plugin after an
//! update. The catalog exposes exactly one position per plugin id (the newest
//! package), so updating never leaves the previous version behind as a second
//! store card.

use crate::plugin_registry::{self, PluginManifest, PluginView};
use crate::plugin_signature;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Absolute path of the package, passed back to `plugin_store_install`.
    pub zip_path: String,
    pub sha256: String,
    pub size_bytes: u64,
    /// True only when the matching `.sig` verifies against the embedded key.
    pub verified: bool,
    pub installable: bool,
    /// `install`, `update`, `repair`, `same`, `downgrade` or `blocked`.
    pub action: String,
    pub reason: Option<String>,
    pub permissions: Vec<String>,
    pub window_ids: Vec<String>,
    pub has_sidecar: bool,
    pub compatible: bool,
    pub installed_version: Option<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoreCatalog {
    /// Directory that was scanned, absent when none of the candidates exists.
    pub directory: Option<String>,
    /// Hard failure while scanning; the install/installed lists stay usable.
    pub error: Option<String>,
    /// Packages that could not be read or parsed. Kept out of `entries`.
    pub problems: Vec<String>,
    pub entries: Vec<StoreEntry>,
}

fn official_candidates(app: &AppHandle) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    // In development the source directory is the editable drop-in folder;
    // `tauri build` also copies it to the resource dir, which would otherwise
    // shadow changes made after the last build.
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../official"));
    if let Ok(resource) = app.path().resource_dir() {
        candidates.push(resource.join("official"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("official"));
            candidates.push(dir.join("resources").join("official"));
        }
    }
    candidates
}

/// First candidate that exists. The error names every path that was tried so
/// a packaged app missing `official/` is diagnosable from the store UI.
pub fn official_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let candidates = official_candidates(app);
    for candidate in &candidates {
        if candidate.is_dir() {
            return Ok(candidate.clone());
        }
    }
    Err(format!(
        "找不到官方插件目录，已尝试：{}",
        candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join("；")
    ))
}

fn compatibility(manifest: &PluginManifest) -> (bool, Option<String>) {
    let host = env!("CARGO_PKG_VERSION");
    let Ok(requirement) = semver::VersionReq::parse(&manifest.engines.pet) else {
        return (false, Some("engines.pet is not a semver range".into()));
    };
    match semver::Version::parse(host) {
        Ok(version) if requirement.matches(&version) => (true, None),
        _ => (
            false,
            Some(format!(
                "需要桌宠 {}，当前 {}",
                manifest.engines.pet, host
            )),
        ),
    }
}

fn action_for(installed: Option<&PluginView>, version: &str) -> (&'static str, Option<String>) {
    let Some(installed) = installed else {
        return ("install", None);
    };
    if installed.version == version {
        if installed.integrity == "ok" {
            return ("same", None);
        }
        return (
            "repair",
            Some("已安装文件与清单不一致，可重新安装修复。".into()),
        );
    }
    let newer = semver::Version::parse(version);
    let current = semver::Version::parse(&installed.version);
    if let (Ok(newer), Ok(current)) = (newer, current) {
        if newer < current {
            return (
                "downgrade",
                Some(format!("已安装更高版本 v{}", installed.version)),
            );
        }
    }
    ("update", None)
}

fn permission_labels(manifest: &PluginManifest) -> Vec<String> {
    let mut labels = Vec::new();
    if manifest.sidecar.is_some() {
        labels.push("本机程序（sidecar）".to_string());
    }
    if !manifest.contributes.windows.is_empty() {
        labels.push(format!("{} 个窗口", manifest.contributes.windows.len()));
    }
    if !manifest.contributes.settings.is_empty() {
        labels.push(format!("设置页 {} 行", manifest.contributes.settings.len()));
    }
    // A window that opens by itself is something the user should know before
    // confirming the install, not discover at the next pet start.
    let autostart_windows = manifest.autostart_declared().count();
    if autostart_windows > 0 {
        labels.push(format!("{autostart_windows} 个随桌宠自动打开的窗口"));
    }
    if manifest
        .contributes
        .menu
        .get("label")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|label| !label.is_empty())
    {
        labels.push("菜单项".to_string());
    }
    labels
}

fn version_is_newer(candidate: &str, current: &str) -> bool {
    match (
        semver::Version::parse(candidate),
        semver::Version::parse(current),
    ) {
        (Ok(candidate), Ok(current)) => candidate > current,
        // Manifest validation already requires normalized semver; a package
        // that still fails to parse never beats one that parses.
        (Ok(_), Err(_)) => true,
        _ => false,
    }
}

/// Collapse the scanned packages to one entry per plugin id, keeping the
/// newest version. Packages older than what is installed are dropped instead
/// of surfacing as a "cannot install" card for a version the user has already
/// moved past.
fn newest_entries(mut entries: Vec<StoreEntry>) -> Vec<StoreEntry> {
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    let mut kept: Vec<StoreEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match kept.last_mut() {
            Some(current) if current.id == entry.id => {
                if version_is_newer(&entry.version, &current.version) {
                    *current = entry;
                }
            }
            _ => kept.push(entry),
        }
    }
    kept.retain(|entry| entry.action != "downgrade");
    kept
}

fn scan_dir(verify: impl Fn(&[u8], &str) -> bool, dir: &Path, installed: &[PluginView]) -> StoreCatalog {
    let mut catalog = StoreCatalog {
        directory: Some(dir.display().to_string()),
        ..StoreCatalog::default()
    };
    let by_id: std::collections::HashMap<&str, &PluginView> = installed
        .iter()
        .map(|plugin| (plugin.id.as_str(), plugin))
        .collect();

    let mut zips: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
            })
            .collect(),
        Err(error) => {
            catalog.error = Some(format!("读取官方目录失败：{error}"));
            return catalog;
        }
    };
    zips.sort();

    for zip in zips {
        let label = zip
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let bytes = match fs::read(&zip) {
            Ok(bytes) => bytes,
            Err(error) => {
                catalog.problems.push(format!("{label}: {error}"));
                continue;
            }
        };
        let signature_path = zip.with_extension("sig");
        let signature = fs::read_to_string(&signature_path).ok();
        let verified = signature
            .as_deref()
            .map(|signature| verify(&bytes, signature.trim()))
            .unwrap_or(false);
        let manifest = match plugin_registry::manifest_from_bytes(&bytes) {
            Ok(manifest) => manifest,
            Err(error) => {
                catalog.problems.push(format!("{label}: {error}"));
                continue;
            }
        };
        let (compatible, compatibility_reason) = compatibility(&manifest);
        let installed_plugin = by_id.get(manifest.id.as_str()).copied();
        let (action, action_reason) = action_for(installed_plugin, &manifest.version);
        let mut reason = action_reason.or(compatibility_reason);
        let mut installable = verified && compatible && matches!(action, "install" | "update" | "repair");
        if !verified {
            reason = Some(
                if signature.is_none() {
                    "缺少同名 .sig，未验证的包不能作为官方安装"
                } else {
                    "签名无效，已拒绝作为官方包"
                }
                .to_string(),
            );
        }
        if !compatible {
            installable = false;
        }
        let mut digest = Sha256::new();
        digest.update(&bytes);
        catalog.entries.push(StoreEntry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            zip_path: zip.display().to_string(),
            sha256: digest
                .finalize()
                .iter()
                .map(|byte| format!("{:02x}", byte))
                .collect(),
            size_bytes: bytes.len() as u64,
            verified,
            installable,
            action: action.to_string(),
            reason,
            permissions: permission_labels(&manifest),
            window_ids: manifest
                .contributes
                .windows
                .iter()
                .map(|window| window.id.clone())
                .collect(),
            has_sidecar: manifest.sidecar.is_some(),
            compatible,
            installed_version: installed_plugin.map(|plugin| plugin.version.clone()),
        });
    }
    catalog.entries = newest_entries(catalog.entries);
    catalog.entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    catalog
}

#[tauri::command]
pub fn plugin_store_catalog(app: AppHandle) -> StoreCatalog {
    let installed = plugin_registry::list(&app)
        .map(|plugins| plugins.iter().map(plugin_registry::view).collect::<Vec<_>>())
        .unwrap_or_default();
    let dir = match official_dir(&app) {
        Ok(dir) => dir,
        Err(error) => {
            return StoreCatalog {
                error: Some(error),
                ..StoreCatalog::default()
            }
        }
    };
    scan_dir(plugin_signature::verify, &dir, &installed)
}

#[tauri::command]
pub fn plugin_store_install(app: AppHandle, zip_path: String) -> Result<PluginView, String> {
    let dir = official_dir(&app)?;
    let dir = dir.canonicalize().map_err(|error| error.to_string())?;
    let path = PathBuf::from(&zip_path);
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    if !canonical.starts_with(&dir) {
        return Err("只能安装官方目录里的包。".into());
    }
    let bytes = fs::read(&canonical).map_err(|error| error.to_string())?;
    let signature_path = canonical.with_extension("sig");
    let signature = fs::read_to_string(&signature_path)
        .map_err(|_| "官方包缺少同名 .sig，已拒绝安装。".to_string())?;
    if !plugin_signature::verify(&bytes, signature.trim()) {
        return Err("官方包签名无效，已拒绝安装。".into());
    }

    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    // Unpack and validate before stopping the running plugin: any failure here
    // leaves the installed version and its open windows untouched.
    let staged = plugin_registry::stage_bytes(&root, &bytes)?;
    crate::plugin_host::prepare_replacement(&app, &staged.manifest.id);
    let installed = plugin_registry::commit_staged_for_app(staged, "official", &app)?;
    crate::plugin_host::start_with_pet_background(&app);
    Ok(plugin_registry::view(&installed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn plugin_zip(id: &str, version: &str) -> Vec<u8> {
        zip_with_windows(
            id,
            version,
            r#"[{"id":"main","title":"示例","width":400,"height":300}]"#,
        )
    }

    /// A package with the given `contributes.windows` JSON.
    fn zip_with_windows(id: &str, version: &str, windows: &str) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            writer.start_file("plugin.json", options).unwrap();
            writer
                .write_all(
                    format!(
                        r#"{{"schemaVersion":1,"id":"{id}","name":"示例","version":"{version}","engines":{{"pet":">=0.1.0, <0.2.0","api":1}},"entry":{{"ui":"ui/index.html"}},"contributes":{{"windows":{windows}}}}}"#
                    )
                    .as_bytes(),
                )
                .unwrap();
            writer.start_file("ui/index.html", options).unwrap();
            writer.write_all(b"<!doctype html>").unwrap();
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    fn installed(id: &str, version: &str, integrity: &str) -> PluginView {
        PluginView {
            id: id.into(),
            name: "示例".into(),
            version: version.into(),
            source: "official".into(),
            integrity: integrity.into(),
            installed_at: 0,
            entry_ui: "ui/index.html".into(),
            window_ids: vec!["main".into()],
            has_sidecar: false,
            menu_label: String::new(),
            menu_order: 100,
            menu_hidden: false,
            menu_icon: None,
            default_window: Some("main".into()),
            menu_window: None,
            compatible: true,
            reason: None,
            previous_version: None,
            settings_entries: Vec::new(),
        }
    }

    #[test]
    fn semver_actions_cover_install_update_same_downgrade_and_repair() {
        assert_eq!(action_for(None, "1.0.0").0, "install");
        assert_eq!(
            action_for(Some(&installed("a", "0.9.0", "ok")), "1.0.0").0,
            "update"
        );
        assert_eq!(
            action_for(Some(&installed("a", "1.0.0", "ok")), "1.0.0").0,
            "same"
        );
        assert_eq!(
            action_for(Some(&installed("a", "1.0.0", "modified")), "1.0.0").0,
            "repair"
        );
        assert_eq!(
            action_for(Some(&installed("a", "1.1.0", "ok")), "1.0.0").0,
            "downgrade"
        );
    }

    #[test]
    fn scans_zip_and_sig_pairs_and_marks_missing_signature() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("alpha-0.1.0.zip"), plugin_zip("com.example.alpha", "0.1.0")).unwrap();
        fs::write(dir.path().join("alpha-0.1.0.sig"), "00".repeat(64)).unwrap();
        fs::write(dir.path().join("other-0.1.0.zip"), plugin_zip("com.example.other", "0.1.0")).unwrap();

        let catalog = scan_dir(|_, _| true, dir.path(), &[]);
        assert_eq!(catalog.entries.len(), 2);
        let alpha = catalog
            .entries
            .iter()
            .find(|entry| entry.id == "com.example.alpha")
            .unwrap();
        assert!(alpha.verified && alpha.installable);
        assert_eq!(alpha.action, "install");
        let other = catalog
            .entries
            .iter()
            .find(|entry| entry.id == "com.example.other")
            .unwrap();
        assert!(!other.verified && !other.installable);
        assert!(other.reason.as_deref().unwrap_or_default().contains(".sig"));
    }

    #[test]
    fn keeps_only_the_newest_version_of_a_plugin() {
        let dir = tempfile::tempdir().unwrap();
        for version in ["0.1.1", "0.1.2", "0.1.3"] {
            fs::write(
                dir.path().join(format!("alpha-{version}.zip")),
                plugin_zip("com.example.alpha", version),
            )
            .unwrap();
            fs::write(dir.path().join(format!("alpha-{version}.sig")), "00".repeat(64)).unwrap();
        }
        let installed = vec![installed("com.example.alpha", "0.1.2", "ok")];
        let catalog = scan_dir(|_, _| true, dir.path(), &installed);
        assert_eq!(catalog.entries.len(), 1);
        let entry = &catalog.entries[0];
        assert_eq!(entry.version, "0.1.3");
        assert_eq!(entry.action, "update");
        assert_eq!(entry.installed_version.as_deref(), Some("0.1.2"));
    }

    #[test]
    fn hides_packages_older_than_the_installed_version() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("alpha-0.1.2.zip"),
            plugin_zip("com.example.alpha", "0.1.2"),
        )
        .unwrap();
        fs::write(dir.path().join("alpha-0.1.2.sig"), "00".repeat(64)).unwrap();
        let installed = vec![installed("com.example.alpha", "0.1.3", "ok")];
        let catalog = scan_dir(|_, _| true, dir.path(), &installed);
        assert!(catalog.entries.is_empty());
    }

    #[test]
    fn bad_zip_is_reported_as_problem_not_an_entry() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("broken-0.1.0.zip"), b"not a zip").unwrap();
        fs::write(dir.path().join("broken-0.1.0.sig"), "00".repeat(64)).unwrap();
        let catalog = scan_dir(|_, _| true, dir.path(), &[]);
        assert!(catalog.entries.is_empty());
        assert_eq!(catalog.problems.len(), 1);
    }

    #[test]
    fn missing_directory_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = scan_dir(|_, _| true, &dir.path().join("nope"), &[]);
        assert!(catalog.error.is_some());
    }

    /// A window that opens by itself is shown as a capability before the user
    /// confirms an install; ordinary windows and edge windows without
    /// `autostart: true` do not add the label.
    #[test]
    fn autostart_windows_are_listed_as_a_capability() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("edge-0.1.0.zip"),
            zip_with_windows(
                "com.example.edge",
                "0.1.0",
                r#"[{"id":"rail","role":"edge","autostart":true,"width":480},
                    {"id":"main","title":"示例","width":400,"height":300},
                    {"id":"quiet","role":"edge","autostart":false,"width":100}]"#,
            ),
        )
        .unwrap();
        fs::write(dir.path().join("edge-0.1.0.sig"), "00".repeat(64)).unwrap();
        fs::write(dir.path().join("plain-0.1.0.zip"), plugin_zip("com.example.plain", "0.1.0")).unwrap();
        fs::write(dir.path().join("plain-0.1.0.sig"), "00".repeat(64)).unwrap();

        let catalog = scan_dir(|_, _| true, dir.path(), &[]);
        let edge = catalog
            .entries
            .iter()
            .find(|entry| entry.id == "com.example.edge")
            .unwrap();
        assert!(edge
            .permissions
            .contains(&"1 个随桌宠自动打开的窗口".to_string()));
        // 贴边窗口和普通窗口一样计入窗口数。
        assert!(edge.permissions.contains(&"3 个窗口".to_string()));
        let plain = catalog
            .entries
            .iter()
            .find(|entry| entry.id == "com.example.plain")
            .unwrap();
        assert!(!plain
            .permissions
            .iter()
            .any(|label| label.contains("自动打开")));
    }
}
