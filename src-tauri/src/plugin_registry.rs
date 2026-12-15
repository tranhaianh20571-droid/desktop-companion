use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use zip::ZipArchive;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub engines: Engines,
    pub entry: Entry,
    pub contributes: Contributes,
    #[serde(default)]
    pub permissions: Value,
    #[serde(default)]
    pub sidecar: Option<SidecarManifest>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Engines {
    pub pet: String,
    pub api: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub ui: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contributes {
    pub windows: Vec<WindowContribution>,
    #[serde(default)]
    pub menu: Value,
    /// Rows this plugin adds to the pet's Settings popup.
    #[serde(default)]
    pub settings: Vec<SettingsContribution>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsContribution {
    /// Row text. Falls back to the plugin name in `view`.
    #[serde(default)]
    pub label: String,
    /// Optional package-relative icon path.
    #[serde(default)]
    pub icon: Option<String>,
    /// Contributed window id opened when the row is clicked.
    pub window: String,
    /// Lower comes first. Defaults to 100.
    #[serde(default)]
    pub order: i64,
}

/// One row a plugin contributes to the pet menu or the Settings popup.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    pub id: String,
    pub label: String,
    /// `data:` URL of the plugin's own icon, or None for the host default.
    #[serde(default)]
    pub icon: Option<String>,
    pub window: String,
    pub order: i64,
}

/// Window role: borderless, transparent and anchored to the pet.
pub const POPUP_ROLE: &str = "popup";
/// Window role: borderless, transparent, always on top, docked to the
/// top-right corner of the primary monitor's work area.
pub const EDGE_ROLE: &str = "edge";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowContribution {
    pub id: String,
    /// Native window title. Only `edge` windows may omit it; those fall back
    /// to the plugin name.
    #[serde(default)]
    pub title: Option<String>,
    pub width: f64,
    /// Initial height in logical pixels. `edge` windows may omit it: the host
    /// stretches them to the height of the monitor work area.
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub min_width: Option<f64>,
    #[serde(default)]
    pub min_height: Option<f64>,
    /// `popup` windows are borderless, transparent and anchored to the pet.
    /// `edge` windows are docked to the top-right corner of the screen.
    #[serde(default)]
    pub role: Option<String>,
    /// Open this window with the pet instead of waiting for the user. Only
    /// valid with `role: "edge"`, and only honored for plugins that pass
    /// `autostart_permitted`.
    #[serde(default)]
    pub autostart: Option<bool>,
    /// Optional package-relative UI path for this window (defaults to entry.ui).
    #[serde(default)]
    pub ui: Option<String>,
}

impl WindowContribution {
    /// The declared role. An absent or empty `role` means an ordinary window.
    pub fn role(&self) -> Option<&str> {
        match self.role.as_deref() {
            None | Some("") => None,
            Some(role) => Some(role),
        }
    }

    pub fn is_edge(&self) -> bool {
        self.role() == Some(EDGE_ROLE)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarManifest {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub health: HealthManifest,
    #[serde(default)]
    pub restart: Value,
    #[serde(default)]
    pub singleton: bool,
    /// `window` (default) stops the sidecar with the last plugin window.
    /// `pet` keeps it alive until the desktop pet exits, so background
    /// collectors can keep running without an open board.
    #[serde(default)]
    pub lifecycle: String,
    #[serde(default)]
    pub limits: SidecarLimits,
    #[serde(default)]
    pub endpoints: Vec<SidecarEndpoint>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarLimits {
    /// Maximum concurrent `sidecar.call` requests; the health probe is exempt.
    #[serde(default = "default_max_in_flight")]
    pub max_in_flight: usize,
}

fn default_max_in_flight() -> usize {
    2
}

impl Default for SidecarLimits {
    fn default() -> Self {
        Self {
            max_in_flight: default_max_in_flight(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarEndpoint {
    pub id: String,
    pub method: String,
    pub path: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default = "default_max_bytes")]
    pub max_bytes: usize,
}

fn default_timeout_ms() -> u64 {
    10000
}

fn default_max_bytes() -> usize {
    1024 * 1024
}

#[derive(Clone, Serialize, Deserialize)]
pub struct HealthManifest {
    #[serde(default = "default_health_path")]
    pub path: String,
}

impl Default for HealthManifest {
    fn default() -> Self {
        Self {
            path: default_health_path(),
        }
    }
}

fn default_health_path() -> String {
    "/health".to_string()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

fn default_integrity() -> String {
    // Packages installed before the file manifest existed report `unknown`
    // until the first pet start computes and persists their manifest.
    "unknown".to_string()
}

fn default_zip_size() -> u64 {
    0
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    pub version: String,
    pub source: String,
    pub installed_at: u64,
    pub sha256: String,
    /// `ok`, `modified` or `unknown` (legacy manifest without a file list).
    #[serde(default = "default_integrity")]
    pub integrity: String,
    #[serde(default = "default_zip_size")]
    pub zip_size: u64,
    /// Relative path, size and sha256 of every file written at install time.
    #[serde(default)]
    pub files: Vec<FileEntry>,
}

#[derive(Clone)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub current: Current,
    pub root: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source: String,
    /// `ok`, `modified` or `unknown`; computed from the installed file manifest.
    pub integrity: String,
    pub installed_at: u64,
    pub entry_ui: String,
    pub window_ids: Vec<String>,
    pub has_sidecar: bool,
    #[serde(default)]
    pub menu_label: String,
    #[serde(default)]
    pub menu_order: i64,
    /// Current runtime visibility of the plugin's menu row. The manifest value
    /// is used until the plugin calls `menu.setVisible`.
    #[serde(default)]
    pub menu_hidden: bool,
    /// `data:` URL of `contributes.menu.icon`; absent when the plugin ships none.
    #[serde(default)]
    pub menu_icon: Option<String>,
    #[serde(default)]
    pub default_window: Option<String>,
    /// `contributes.menu.window`; the pet menu opens this window when present.
    #[serde(default)]
    pub menu_window: Option<String>,
    /// False when `engines.pet` does not match the running host.
    pub compatible: bool,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub previous_version: Option<String>,
    pub settings_entries: Vec<EntryView>,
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

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or_default()
}

fn next_seq() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{:02x}", byte))
        .collect())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '.')
}

fn valid_window_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

fn valid_endpoint_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '.')
}

fn safe_relative(value: &str) -> bool {
    if value.is_empty() || value.contains('\0') || value.contains('\\') {
        return false;
    }
    let path = Path::new(value);
    if path.is_absolute() {
        return false;
    }
    path.components().all(|component| matches!(component, Component::Normal(_)))
}

fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
    if manifest.schema_version != 1 {
        return Err("unsupported manifest schemaVersion".into());
    }
    if !valid_id(&manifest.id) {
        return Err("invalid plugin id".into());
    }
    let version = semver::Version::parse(&manifest.version)
        .map_err(|_| "plugin version is not semver".to_string())?;
    if version.to_string() != manifest.version {
        return Err("plugin version must be normalized semver".into());
    }
    let host = semver::Version::parse(env!("CARGO_PKG_VERSION"))
        .map_err(|_| "host version invalid".to_string())?;
    let requirement = semver::VersionReq::parse(&manifest.engines.pet)
        .map_err(|_| "engines.pet is not a semver range".to_string())?;
    if !requirement.matches(&host) {
        return Err(format!("host {} does not satisfy engines.pet {}", host, manifest.engines.pet));
    }
    if manifest.engines.api != 1 {
        return Err("unsupported plugin API version".into());
    }
    if !safe_relative(&manifest.entry.ui) {
        return Err("entry.ui must be a safe relative path".into());
    }
    if manifest.contributes.windows.is_empty() {
        return Err("plugin must contribute at least one window".into());
    }
    for window in &manifest.contributes.windows {
        if !valid_window_id(&window.id) {
            return Err(format!("invalid window id: {}", window.id));
        }
        if let Some(role) = window.role() {
            if role != POPUP_ROLE && role != EDGE_ROLE {
                return Err(format!("unsupported window role: {role}"));
            }
        }
        if let Some(ui) = &window.ui {
            if !safe_relative(ui) {
                return Err("window.ui must be a safe relative path".into());
            }
        }
        if window.is_edge() {
            // The width is the only size an edge window keeps: it is docked
            // with it and stretched to the work area height.
            if !(window.width.is_finite() && window.width > 0.0) {
                return Err(format!(
                    "edge window width must be greater than zero: {}",
                    window.id
                ));
            }
        } else {
            if window.autostart.is_some() {
                return Err(format!(
                    "window autostart is only allowed with role edge: {}",
                    window.id
                ));
            }
            if window.title.is_none() {
                return Err(format!("window title is required: {}", window.id));
            }
            if window.height.is_none() {
                return Err(format!("window height is required: {}", window.id));
            }
        }
    }
    if let Some(hidden) = manifest.contributes.menu.get("hidden") {
        if !hidden.is_boolean() {
            return Err("contributes.menu.hidden must be a boolean".into());
        }
    }
    if let Some(icon) = manifest
        .contributes
        .menu
        .get("icon")
        .and_then(Value::as_str)
    {
        if !safe_relative(icon) {
            return Err("contributes.menu.icon must be a safe relative path".into());
        }
    }
    for entry in &manifest.contributes.settings {
        if !manifest
            .contributes
            .windows
            .iter()
            .any(|window| window.id == entry.window)
        {
            return Err(format!(
                "contributes.settings window not contributed: {}",
                entry.window
            ));
        }
        if let Some(icon) = &entry.icon {
            if !safe_relative(icon) {
                return Err("contributes.settings.icon must be a safe relative path".into());
            }
        }
    }
    if let Some(window) = manifest
        .contributes
        .menu
        .get("window")
        .and_then(Value::as_str)
    {
        if !manifest
            .contributes
            .windows
            .iter()
            .any(|entry| entry.id == window)
        {
            return Err(format!(
                "contributes.menu.window is not a declared window: {window}"
            ));
        }
    }
    if let Some(sidecar) = &manifest.sidecar {
        if !safe_relative(&sidecar.command) {
            return Err("sidecar.command must be a safe relative path".into());
        }
        if !sidecar.health.path.starts_with('/') {
            return Err("sidecar.health.path must start with /".into());
        }
        if !sidecar.lifecycle.is_empty()
            && sidecar.lifecycle != "window"
            && sidecar.lifecycle != "pet"
        {
            return Err("sidecar.lifecycle must be window or pet".into());
        }
        if sidecar.limits.max_in_flight == 0 || sidecar.limits.max_in_flight > 8 {
            return Err("sidecar.limits.maxInFlight must be between 1 and 8".into());
        }
        let mut ids = std::collections::HashSet::new();
        for endpoint in &sidecar.endpoints {
            if !valid_endpoint_id(&endpoint.id) {
                return Err(format!("invalid endpoint id: {}", endpoint.id));
            }
            if !ids.insert(endpoint.id.clone()) {
                return Err(format!("duplicate endpoint id: {}", endpoint.id));
            }
            if endpoint.method != "GET" && endpoint.method != "POST" {
                return Err(format!("unsupported endpoint method: {}", endpoint.method));
            }
            if !endpoint.path.starts_with('/') || endpoint.path.contains("..") {
                return Err(format!("unsafe endpoint path: {}", endpoint.path));
            }
            if endpoint.max_bytes == 0 || endpoint.max_bytes > 16 * 1024 * 1024 {
                return Err("endpoint maxBytes out of range".into());
            }
        }
    }
    Ok(())
}

fn plugins_root_at(root: &Path) -> PathBuf {
    root.join("plugins")
}

fn read_manifest(path: &Path) -> Result<PluginManifest, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let manifest: PluginManifest =
        serde_json::from_str(&text).map_err(|error| format!("plugin.json: {error}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn read_current(plugin_dir: &Path) -> Result<Current, String> {
    let text = fs::read_to_string(plugin_dir.join("current.json"))
        .map_err(|_| "plugin current.json missing".to_string())?;
    serde_json::from_str(&text).map_err(|error| format!("current.json: {error}"))
}

fn read_previous(plugin_dir: &Path) -> Option<Current> {
    let text = fs::read_to_string(plugin_dir.join("previous.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_previous(plugin_dir: &Path, previous: Option<&Current>) -> Result<(), String> {
    let path = plugin_dir.join("previous.json");
    if let Some(previous) = previous {
        fs::write(
            &path,
            serde_json::to_vec_pretty(previous).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    } else {
        if path.exists() {
            fs::remove_file(path).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

fn read_manifest_from_archive<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<PluginManifest, String> {
    let mut manifest_file = archive
        .by_name("plugin.json")
        .map_err(|_| "plugin.json must be at the package root".to_string())?;
    let mut manifest_text = String::new();
    manifest_file
        .read_to_string(&mut manifest_text)
        .map_err(|error| error.to_string())?;
    drop(manifest_file);
    let manifest: PluginManifest =
        serde_json::from_str(&manifest_text).map_err(|error| format!("plugin.json: {error}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn manifest_from_bytes(bytes: &[u8]) -> Result<PluginManifest, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    read_manifest_from_archive(&mut archive)
}

fn write_current(plugin_dir: &Path, current: &Current) -> Result<(), String> {
    let path = plugin_dir.join("current.json");
    let temporary = plugin_dir.join(format!(
        ".current-{}-{}.tmp",
        std::process::id(),
        now_seconds()
    ));
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(current).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    fs::rename(&temporary, &path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
}

fn relative_path(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<FileEntry>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let meta = entry.metadata().map_err(|error| error.to_string())?;
        if meta.is_dir() {
            collect_files(root, &entry.path(), out)?;
        } else if meta.is_file() {
            let path = entry.path();
            let Some(relative) = relative_path(root, &path) else {
                continue;
            };
            out.push(FileEntry {
                path: relative,
                size: meta.len(),
                sha256: sha256_file(&path)?,
            });
        }
    }
    Ok(())
}

/// Compare every recorded file against its size and sha256. Missing files and
/// extra files both count as a modification of the installed package.
pub fn verify_files(root: &Path, files: &[FileEntry]) -> bool {
    if files.is_empty() {
        return false;
    }
    for entry in files {
        let path = root.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        let Ok(meta) = fs::metadata(&path) else {
            return false;
        };
        if !meta.is_file() || meta.len() != entry.size {
            return false;
        }
        match sha256_file(&path) {
            Ok(digest) if digest == entry.sha256 => {}
            _ => return false,
        }
    }
    true
}

fn version_dir_for(plugin_dir: &Path, version: &str) -> PathBuf {
    plugin_dir.join("versions").join(version)
}

/// A crash between "move the active version aside" and "rename the staged
/// version into place" leaves `.old-<version>-*`. Restore it before reading.
fn recover_version_dir(plugin_dir: &Path, version: &str) {
    let versions = plugin_dir.join("versions");
    let target = versions.join(version);
    if target.is_dir() {
        return;
    }
    let prefix = format!(".old-{}-", version);
    let Ok(entries) = fs::read_dir(&versions) else {
        return;
    };
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .collect();
    candidates.sort();
    if let Some(candidate) = candidates.pop() {
        let _ = fs::rename(candidate, target);
    }
}

fn cleanup_leftovers(plugin_dir: &Path) {
    let versions = plugin_dir.join("versions");
    let Ok(entries) = fs::read_dir(&versions) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".staging-") {
            let _ = fs::remove_dir_all(entry.path());
            continue;
        }
        if let Some(rest) = name.strip_prefix(".old-") {
            // The suffix after the last dash is the install timestamp; the
            // remainder is the version, which may itself contain dashes.
            let version = rest.rsplit_once('-').map(|(version, _)| version).unwrap_or(rest);
            if versions.join(version).is_dir() {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Remove every version directory that is not the active version, the
/// rollback target, or an in-progress `.staging-*` directory. The keep set is
/// always read from the persisted `current.json` and `previous.json`, never
/// from caller state, and a missing `current.json` leaves the directory alone.
///
/// Cleanup is confined to `versions/`: `data/`, `logs/` and the pointer files
/// live outside it. Returns the directories that could not be removed; callers
/// choose how to record them without interrupting the operation.
pub fn prune_versions_at(plugin_dir: &Path) -> Vec<String> {
    prune_versions_in(plugin_dir)
}

fn prune_versions_in(plugin_dir: &Path) -> Vec<String> {
    let Ok(current) = read_current(plugin_dir) else {
        return Vec::new();
    };
    let previous = read_previous(plugin_dir).map(|previous| previous.version);
    let versions = plugin_dir.join("versions");
    let Ok(entries) = fs::read_dir(&versions) else {
        return Vec::new();
    };
    // If the active directory is missing, a crash between moving it aside and
    // renaming the staged version can leave `.old-<current>-*` as the only
    // copy. Keep it so `recover_version_dir` can restore it before the next
    // cleanup pass removes the remaining backups.
    let current_missing = !versions.join(&current.version).is_dir();
    let recovery_prefix = format!(".old-{}-", current.version);
    let mut failures = Vec::new();
    for entry in entries.flatten() {
        let is_dir = entry
            .file_type()
            .map(|kind| kind.is_dir())
            .unwrap_or(false);
        if !is_dir {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == current.version
            || previous.as_deref() == Some(name.as_str())
            || name.starts_with(".staging-")
            || (current_missing && name.starts_with(&recovery_prefix))
        {
            continue;
        }
        if let Err(error) = fs::remove_dir_all(entry.path()) {
            failures.push(format!("{}: {error}", entry.path().display()));
        }
    }
    failures
}

/// Run version cleanup for every plugin directory under `root`, returning
/// the directories that could not be removed.
pub fn prune_all_versions_at(root: &Path) -> Vec<String> {
    let plugins = plugins_root_at(root);
    let Ok(entries) = fs::read_dir(&plugins) else {
        return Vec::new();
    };
    let mut failures = Vec::new();
    for entry in entries.flatten() {
        let is_dir = entry
            .file_type()
            .map(|kind| kind.is_dir())
            .unwrap_or(false);
        if !is_dir {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        failures.extend(prune_versions_in(&entry.path()));
    }
    failures
}

/// Best-effort startup cleanup for every installed plugin.
pub fn prune_all_versions(app: &AppHandle) {
    let Ok(root) = app.path().app_data_dir() else {
        return;
    };
    log_prune_failures(app, &prune_all_versions_at(&root));
}

fn log_prune_failure(app: &AppHandle, failure: &str) {
    crate::plugin_host::log_window(app, &format!("plugin version prune skipped: {failure}"));
}

fn log_prune_failures(app: &AppHandle, failures: &[String]) {
    for failure in failures {
        log_prune_failure(app, failure);
    }
}

pub struct StagedInstall {
    pub manifest: PluginManifest,
    plugin_dir: PathBuf,
    versions: PathBuf,
    staging: PathBuf,
    files: Vec<FileEntry>,
    sha256: String,
    zip_size: u64,
}

/// Validate and unpack a package into `versions/.staging-*` without touching
/// the active version. The caller may stop the running plugin between this
/// step and `commit_staged`, so every failure before commit leaves the install
/// and its open windows alone.
pub fn stage_bytes(root: &Path, bytes: &[u8]) -> Result<StagedInstall, String> {
    if bytes.len() as u64 > 200 * 1024 * 1024 {
        return Err("plugin package exceeds size limits".into());
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;

    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| error.to_string())?;
        if entry.enclosed_name().is_none() {
            return Err(format!("unsafe zip entry: {}", entry.name()));
        }
        total = total.saturating_add(entry.size());
    }
    if archive.len() > 2000 || total > 200 * 1024 * 1024 {
        return Err("plugin package exceeds size limits".into());
    }

    let manifest = read_manifest_from_archive(&mut archive)?;

    let plugins = plugins_root_at(root);
    let plugin_dir = plugins.join(&manifest.id);
    let versions = plugin_dir.join("versions");
    fs::create_dir_all(&versions).map_err(|error| error.to_string())?;
    cleanup_leftovers(&plugin_dir);

    let staging = versions.join(format!(
        ".staging-{}-{}",
        std::process::id(),
        next_seq()
    ));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;

    let mut files = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let Some(relative) = entry.enclosed_name() else {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("unsafe zip entry: {}", entry.name()));
        };
        let destination = staging.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&destination).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut output = fs::File::create(&destination).map_err(|error| error.to_string())?;
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 65536];
        let mut size = 0u64;
        loop {
            let read = entry.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            digest.update(&buffer[..read]);
            output
                .write_all(&buffer[..read])
                .map_err(|error| error.to_string())?;
            size += read as u64;
        }
        if let Some(relative) = relative_path(&staging, &destination) {
            files.push(FileEntry {
                path: relative,
                size,
                sha256: digest
                    .finalize()
                    .iter()
                    .map(|byte| format!("{:02x}", byte))
                    .collect(),
            });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let entry_ui = staging.join(&manifest.entry.ui);
    if !entry_ui.is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err("entry.ui file missing from package".into());
    }
    if let Some(sidecar) = &manifest.sidecar {
        if !staging.join(&sidecar.command).is_file() {
            let _ = fs::remove_dir_all(&staging);
            return Err("sidecar.command file missing from package".into());
        }
    }

    let mut digest = Sha256::new();
    digest.update(bytes);
    Ok(StagedInstall {
        manifest,
        plugin_dir,
        versions,
        staging,
        files,
        sha256: digest
            .finalize()
            .iter()
            .map(|byte| format!("{:02x}", byte))
            .collect(),
        zip_size: bytes.len() as u64,
    })
}

/// Swap the staged version into place and point `current.json` at it. The
/// active version is moved aside first, so a failed rename never deletes the
/// only copy of the installed plugin.
#[cfg(test)]
pub fn commit_staged(staged: StagedInstall, source: &str) -> Result<InstalledPlugin, String> {
    commit_staged_with_log(staged, source, |_| {})
}

/// Same as `commit_staged`, but records each version-prune failure through
/// `on_prune_failure`. Pruning failures never interrupt the install.
pub fn commit_staged_with_log(
    staged: StagedInstall,
    source: &str,
    mut on_prune_failure: impl FnMut(&str),
) -> Result<InstalledPlugin, String> {
    let StagedInstall {
        manifest,
        plugin_dir,
        versions,
        staging,
        files,
        sha256,
        zip_size,
    } = staged;
    let old_current = read_current(&plugin_dir).ok();
    let old_previous = read_previous(&plugin_dir);
    let version_dir = version_dir_for(&plugin_dir, &manifest.version);
    let backup = versions.join(format!(".old-{}-{}", manifest.version, next_seq()));
    if version_dir.exists() {
        fs::rename(&version_dir, &backup).map_err(|error| {
            let _ = fs::remove_dir_all(&staging);
            error.to_string()
        })?;
    }
    if let Err(error) = fs::rename(&staging, &version_dir) {
        if backup.exists() {
            let _ = fs::rename(&backup, &version_dir);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(error.to_string());
    }

    let current = Current {
        version: manifest.version.clone(),
        source: source.to_string(),
        installed_at: now_seconds(),
        sha256,
        integrity: "ok".to_string(),
        zip_size,
        files,
    };
    if let Err(error) = write_current(&plugin_dir, &current) {
        let _ = fs::remove_dir_all(&version_dir);
        if backup.exists() {
            let _ = fs::rename(&backup, &version_dir);
        }
        return Err(error);
    }
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    let previous = match old_current {
        Some(old) if old.version != current.version => Some(old),
        _ => old_previous,
    }
    .filter(|old| versions.join(&old.version).is_dir());
    write_previous(&plugin_dir, previous.as_ref())?;
    for failure in prune_versions_at(&plugin_dir) {
        on_prune_failure(&failure);
    }

    Ok(InstalledPlugin {
        manifest,
        current,
        root: version_dir,
    })
}

/// Commit a staged install and log any version-prune failure the same way
/// startup cleanup does.
pub fn commit_staged_for_app(
    staged: StagedInstall,
    source: &str,
    app: &AppHandle,
) -> Result<InstalledPlugin, String> {
    commit_staged_with_log(staged, source, |failure| {
        log_prune_failure(app, failure);
    })
}

#[cfg(test)]
pub fn install_bytes_at(
    root: &Path,
    bytes: &[u8],
    source: &str,
) -> Result<InstalledPlugin, String> {
    commit_staged(stage_bytes(root, bytes)?, source)
}

#[cfg(test)]
pub fn install_local_at(
    root: &Path,
    zip_path: &Path,
    source: &str,
) -> Result<InstalledPlugin, String> {
    let bytes = fs::read(zip_path).map_err(|error| error.to_string())?;
    install_bytes_at(root, &bytes, source)
}

pub fn install_local(
    app: &AppHandle,
    zip_path: &Path,
    source: &str,
) -> Result<InstalledPlugin, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    let bytes = fs::read(zip_path).map_err(|error| error.to_string())?;
    let staged = stage_bytes(&root, &bytes)?;
    commit_staged_for_app(staged, source, app)
}

pub fn list_at(root: &Path) -> Result<Vec<InstalledPlugin>, String> {
    let plugins = plugins_root_at(root);
    if !plugins.exists() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for entry in fs::read_dir(&plugins).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let plugin_dir = entry.path();
        let Ok(current) = read_current(&plugin_dir) else {
            continue;
        };
        recover_version_dir(&plugin_dir, &current.version);
        let manifest_path = plugin_dir
            .join("versions")
            .join(&current.version)
            .join("plugin.json");
        let Ok(manifest) = read_manifest(&manifest_path) else {
            continue;
        };
        let version_dir = plugin_dir.join("versions").join(&current.version);
        result.push(InstalledPlugin {
            manifest,
            current,
            root: version_dir,
        });
    }
    result.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    Ok(result)
}

pub fn list(app: &AppHandle) -> Result<Vec<InstalledPlugin>, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    list_at(&root)
}

pub fn resolve_at(root: &Path, id: &str) -> Result<InstalledPlugin, String> {
    if !valid_id(id) {
        return Err("invalid plugin id".into());
    }
    let plugin_dir = plugins_root_at(root).join(id);
    let current = read_current(&plugin_dir)?;
    recover_version_dir(&plugin_dir, &current.version);
    let version_dir = plugin_dir.join("versions").join(&current.version);
    let manifest = read_manifest(&version_dir.join("plugin.json"))?;
    Ok(InstalledPlugin {
        manifest,
        current,
        root: version_dir,
    })
}

pub fn resolve(app: &AppHandle, id: &str) -> Result<InstalledPlugin, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    resolve_at(&root, id)
}

/// Plugin ids allowed to use `lifecycle: pet` or a window with `autostart`.
/// The file lives outside `src-tauri/src/` so the host boundary gate can keep
/// scanning the source for business words without matching this whitelist.
pub const OFFICIAL_IDS: &str = include_str!("../official-ids.txt");

pub fn official_id_allowed(id: &str) -> bool {
    OFFICIAL_IDS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .any(|line| line == id)
}

/// Whether a plugin may run something without the user opening it: a
/// persistent sidecar or a window declared with `autostart`. It is a
/// permission granted by the compile-time official id list plus a clean file
/// manifest; the `source` label alone never grants it.
pub fn autostart_permitted(id: &str, integrity: &str) -> bool {
    official_id_allowed(id) && integrity == "ok"
}

impl PluginManifest {
    /// Whether the menu row starts hidden. Older manifests without the field
    /// keep the historical visible behavior.
    pub fn menu_hidden(&self) -> bool {
        self.contributes
            .menu
            .get("hidden")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// Windows declared with `autostart: true`, before the permission check.
    pub fn autostart_declared(&self) -> impl Iterator<Item = &WindowContribution> {
        self.contributes
            .windows
            .iter()
            .filter(|window| window.is_edge() && window.autostart == Some(true))
    }
}

/// The windows of a plugin that start with the pet: those declared with
/// `autostart: true`, and only while the plugin passes `autostart_permitted`.
pub fn autostart_plan<'a>(
    id: &str,
    integrity: &str,
    manifest: &'a PluginManifest,
) -> Vec<&'a WindowContribution> {
    if !autostart_permitted(id, integrity) {
        return Vec::new();
    }
    manifest.autostart_declared().collect()
}

/// Compute the file manifest for packages installed before it existed, then
/// compare every file in `versions/<current.version>`.
///
/// Returns `ok` or `modified`. `source` is deliberately not consulted: source
/// is a label, not a permission.
pub fn check_integrity_at(root: &Path, id: &str) -> Result<String, String> {
    let plugin = resolve_at(root, id)?;
    let plugin_dir = plugins_root_at(root).join(id);
    let mut current = plugin.current.clone();
    if current.files.is_empty() {
        let mut files = Vec::new();
        collect_files(&plugin.root, &plugin.root, &mut files)?;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        current.files = files;
        current.integrity = "ok".to_string();
        write_current(&plugin_dir, &current)?;
        return Ok(current.integrity);
    }
    let status = if verify_files(&plugin.root, &current.files) {
        "ok"
    } else {
        "modified"
    };
    if current.integrity != status {
        current.integrity = status.to_string();
        write_current(&plugin_dir, &current)?;
    }
    Ok(status.to_string())
}

pub fn check_integrity(app: &AppHandle, id: &str) -> Result<String, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    check_integrity_at(&root, id)
}

pub fn uninstall_at(root: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("invalid plugin id".into());
    }
    let plugin_dir = plugins_root_at(root).join(id);
    if !plugin_dir.exists() {
        return Ok(());
    }
    let versions = plugin_dir.join("versions");
    if versions.exists() {
        fs::remove_dir_all(&versions).map_err(|error| error.to_string())?;
    }
    let current = plugin_dir.join("current.json");
    if current.exists() {
        fs::remove_file(&current).map_err(|error| error.to_string())?;
    }
    let previous = plugin_dir.join("previous.json");
    if previous.exists() {
        fs::remove_file(&previous).map_err(|error| error.to_string())?;
    }
    // Keep data/ and logs/ so reinstalling can reuse the plugin's local state.
    if let Ok(entries) = fs::read_dir(&plugin_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(".staging-") && entry.path().is_dir() {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(())
}

pub fn uninstall(app: &AppHandle, id: &str) -> Result<(), String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    uninstall_at(&root, id)
}

pub fn rollback_at(root: &Path, id: &str) -> Result<InstalledPlugin, String> {
    if !valid_id(id) {
        return Err("invalid plugin id".into());
    }
    let plugin_dir = plugins_root_at(root).join(id);
    let current = read_current(&plugin_dir)?;
    let previous = read_previous(&plugin_dir).ok_or_else(|| "没有可回滚的版本".to_string())?;
    let versions = plugin_dir.join("versions");
    let target_root = versions.join(&previous.version);
    if !target_root.is_dir() {
        return Err(format!("回滚目标 v{} 不存在", previous.version));
    }
    let manifest = read_manifest(&target_root.join("plugin.json"))?;
    fs::write(
        plugin_dir.join("current.json"),
        serde_json::to_vec_pretty(&previous).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    write_previous(&plugin_dir, Some(&current))?;
    Ok(InstalledPlugin {
        manifest,
        current: previous,
        root: target_root,
    })
}

pub fn rollback(app: &AppHandle, id: &str) -> Result<InstalledPlugin, String> {
    let root = app.path().app_data_dir().map_err(|error| error.to_string())?;
    rollback_at(&root, id)
}

/// Upper bound for a contributed icon. Icons are embedded in `plugin_list`
/// responses as data URLs, so keep them small.
const MAX_ICON_BYTES: u64 = 64 * 1024;

/// Read a contributed icon from the package and return it as a `data:` URL.
/// PNG and SVG only, so the host never embeds unknown content in its own webview.
fn read_icon(plugin: &InstalledPlugin, relative: &str) -> Result<String, String> {
    if !safe_relative(relative) {
        return Err("icon must be a safe relative path".into());
    }
    let canonical_root = plugin.root.canonicalize().map_err(|error| error.to_string())?;
    let canonical = plugin
        .root
        .join(relative)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if !canonical.starts_with(&canonical_root) {
        return Err("icon escaped package".into());
    }
    let meta = canonical.metadata().map_err(|error| error.to_string())?;
    if meta.len() > MAX_ICON_BYTES {
        return Err("icon exceeds 64 KiB".into());
    }
    let content_type = match canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => return Err("icon must be a .png or .svg file".into()),
    };
    let bytes = fs::read(&canonical).map_err(|error| error.to_string())?;
    Ok(format!(
        "data:{content_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

pub fn view(plugin: &InstalledPlugin) -> PluginView {
    view_with_menu_hidden(plugin, plugin.manifest.menu_hidden())
}

/// Build the frontend view with the current in-memory menu visibility.
pub fn view_with_menu_hidden(plugin: &InstalledPlugin, menu_hidden: bool) -> PluginView {
    let menu = &plugin.manifest.contributes.menu;
    let menu_label = menu
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or(&plugin.manifest.name)
        .to_string();
    let menu_order = menu.get("order").and_then(Value::as_i64).unwrap_or(100);
    let menu_icon = menu
        .get("icon")
        .and_then(Value::as_str)
        .and_then(|relative| read_icon(plugin, relative).ok());
    let window_ids: Vec<String> = plugin
        .manifest
        .contributes
        .windows
        .iter()
        .map(|window| window.id.clone())
        .collect();
    // `validate_manifest` already rejects rows that point at a window the plugin
    // does not contribute, so every row here is openable.
    let settings_entries = plugin
        .manifest
        .contributes
        .settings
        .iter()
        .enumerate()
        .map(|(index, entry)| EntryView {
            // Include the manifest index: two rows may point at the same window
            // and still need distinct ids for the host UI's keys.
            id: format!("{}#{}", plugin.manifest.id, index),
            label: if entry.label.trim().is_empty() {
                plugin.manifest.name.clone()
            } else {
                entry.label.clone()
            },
            icon: entry
                .icon
                .as_deref()
                .and_then(|relative| read_icon(plugin, relative).ok()),
            window: entry.window.clone(),
            order: entry.order,
        })
        .collect();
    let versions = plugin.root.parent();
    let previous_version = versions.and_then(|versions| {
        let plugin_dir = versions.parent()?;
        read_previous(plugin_dir)
            .filter(|previous| versions.join(&previous.version).is_dir())
            .map(|previous| previous.version)
    });
    let (compatible, reason) = compatibility(&plugin.manifest);
    PluginView {
        id: plugin.manifest.id.clone(),
        name: plugin.manifest.name.clone(),
        version: plugin.manifest.version.clone(),
        source: plugin.current.source.clone(),
        integrity: plugin.current.integrity.clone(),
        installed_at: plugin.current.installed_at,
        entry_ui: plugin.manifest.entry.ui.clone(),
        default_window: window_ids.first().cloned(),
        menu_window: menu
            .get("window")
            .and_then(Value::as_str)
            .filter(|window| window_ids.iter().any(|id| id == window))
            .map(str::to_string),
        compatible,
        reason,
        window_ids,
        has_sidecar: plugin.manifest.sidecar.is_some(),
        menu_label,
        menu_order,
        menu_hidden,
        menu_icon,
        previous_version,
        settings_entries,
    }
}

pub fn read_ui_file(plugin: &InstalledPlugin, relative: &str) -> Result<Vec<u8>, String> {
    if !safe_relative(relative) {
        return Err("unsafe plugin asset path".into());
    }
    let path = plugin.root.join(relative);
    let canonical_root = plugin.root.canonicalize().map_err(|error| error.to_string())?;
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    if !canonical.starts_with(&canonical_root) {
        return Err("plugin asset escaped package".into());
    }
    fs::read(&canonical).map_err(|error| error.to_string())
}

pub fn content_type(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn make_zip_version(path: &Path, version: &str) {
        let file = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        let manifest = format!(
            r#"{{
              "schemaVersion": 1,
              "id": "com.example.hello",
              "name": "Hello",
              "version": "{version}",
              "engines": {{ "pet": ">=0.1.0, <0.2.0", "api": 1 }},
              "entry": {{ "ui": "ui/index.html" }},
              "contributes": {{ "windows": [{{ "id": "hello", "title": "Hello", "width": 600, "height": 400 }}] }},
              "sidecar": {{ "command": "bin/sidecar.py", "args": [], "health": {{ "path": "/health" }} }}
            }}"#
        );
        zip.start_file("plugin.json", options).unwrap();
        zip.write_all(manifest.as_bytes()).unwrap();
        zip.start_file("ui/index.html", options).unwrap();
        zip.write_all(b"<html>hello</html>").unwrap();
        zip.start_file("bin/sidecar.py", options).unwrap();
        zip.write_all(b"print('sidecar')").unwrap();
        zip.finish().unwrap();
    }

    fn make_zip(path: &Path) {
        make_zip_version(path, "0.1.0");
    }

    /// Build a package from a full manifest plus extra files, for manifest
    /// validation and contributed-icon tests.
    fn make_custom_zip(path: &Path, manifest: &str, files: &[(&str, &[u8])]) {
        let file = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        zip.start_file("plugin.json", options).unwrap();
        zip.write_all(manifest.as_bytes()).unwrap();
        zip.start_file("ui/index.html", options).unwrap();
        zip.write_all(b"<html>hello</html>").unwrap();
        for (name, bytes) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn manifest_with(contributes: &str) -> String {
        format!(
            r#"{{
              "schemaVersion": 1,
              "id": "com.example.hello",
              "name": "Hello",
              "version": "0.1.0",
              "engines": {{ "pet": ">=0.1.0, <0.2.0", "api": 1 }},
              "entry": {{ "ui": "ui/index.html" }},
              "contributes": {{ "windows": [{{ "id": "main", "title": "Main", "width": 600, "height": 400 }}], {contributes} }}
            }}"#
        )
    }

    #[test]
    fn example_plugin_manifest_is_valid() {
        let manifest = include_str!("../../examples/hello-plugin/plugin.json");
        let parsed: PluginManifest = serde_json::from_str(manifest).unwrap();
        validate_manifest(&parsed).unwrap();
        assert_eq!(parsed.id, "com.desktopcompanion.hello");
    }

    #[test]
    fn menu_window_must_be_declared() {
        let manifest = manifest_with(r#""menu": { "label": "Hello", "window": "missing" }"#);
        let parsed: PluginManifest = serde_json::from_str(&manifest).unwrap();
        assert!(validate_manifest(&parsed).is_err());
    }

    #[test]
    fn menu_hidden_defaults_to_false_and_honors_manifest_boolean() {
        let root = tempfile::tempdir().unwrap();
        for (contributes, expected) in [
            (r#""menu": { "label": "Hello" }"#, false),
            (r#""menu": { "hidden": false }"#, false),
            (r#""menu": { "hidden": true }"#, true),
        ] {
            let zip_path = root.path().join("menu.zip");
            make_custom_zip(&zip_path, &manifest_with(contributes), &[]);
            let plugin = install_local_at(root.path(), &zip_path, "local").unwrap();
            assert_eq!(plugin.manifest.menu_hidden(), expected);
            assert_eq!(view(&plugin).menu_hidden, expected);
        }
    }

    #[test]
    fn menu_hidden_rejects_non_boolean_values() {
        let root = tempfile::tempdir().unwrap();
        for hidden in [r#""true""#, "1", "null", "{}"] {
            let zip_path = root.path().join("bad-menu.zip");
            let manifest = manifest_with(&format!(r#""menu": {{ "hidden": {hidden} }}"#));
            make_custom_zip(&zip_path, &manifest, &[]);
            let error = install_local_at(root.path(), &zip_path, "local")
                .err()
                .expect("non-boolean menu.hidden must be rejected");
            assert!(error.contains("contributes.menu.hidden must be a boolean"), "{error}");
        }
    }

    #[test]
    fn sidecar_in_flight_limit_is_bounded() {
        let manifest = r#"{
          "schemaVersion": 1,
          "id": "com.example.hello",
          "name": "Hello",
          "version": "0.1.0",
          "engines": { "pet": ">=0.1.0, <0.2.0", "api": 1 },
          "entry": { "ui": "ui/index.html" },
          "contributes": { "windows": [{ "id": "main", "title": "Main", "width": 600, "height": 400 }] },
          "sidecar": { "command": "bin/x.exe", "limits": { "maxInFlight": 0 } }
        }"#;
        let parsed: PluginManifest = serde_json::from_str(manifest).unwrap();
        assert!(validate_manifest(&parsed).is_err());
    }

    #[test]
    fn old_manifest_without_icon_or_settings_still_installs() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("old.zip");
        make_zip(&zip_path);
        let plugin = install_local_at(root.path(), &zip_path, "local").unwrap();
        let v = view(&plugin);
        // 插件没写新字段：图标回落为空，设置行留空，旧插件行为不变。
        assert_eq!(v.menu_icon, None);
        assert!(v.settings_entries.is_empty());
    }

    #[test]
    fn menu_and_settings_icons_are_read_as_data_urls() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("icons.zip");
        make_custom_zip(
            &zip_path,
            &manifest_with(
                r#"
                  "menu": { "label": "Hello", "icon": "ui/icon.svg", "order": 5 },
                  "settings": [
                    { "label": "管理", "icon": "ui/gear.png", "window": "main", "order": 10 },
                    { "window": "main" }
                  ]
                "#,
            ),
            &[
                ("ui/icon.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
                ("ui/gear.png", b"\x89PNG\r\n\x1a\nfake"),
            ],
        );
        let plugin = install_local_at(root.path(), &zip_path, "local").unwrap();
        let v = view(&plugin);
        assert_eq!(v.menu_label, "Hello");
        assert_eq!(v.menu_order, 5);
        assert!(v.menu_icon.as_deref().unwrap().starts_with("data:image/svg+xml;base64,"));
        assert_eq!(v.settings_entries.len(), 2);
        let first = &v.settings_entries[0];
        assert_eq!(first.label, "管理");
        assert_eq!(first.window, "main");
        assert_eq!(first.order, 10);
        assert!(first.icon.as_deref().unwrap().starts_with("data:image/png;base64,"));
        // 第二行没写 label：回落为插件名；没写 icon：为空，前端用默认图标。
        let second = &v.settings_entries[1];
        assert_eq!(second.label, "Hello");
        assert_eq!(second.icon, None);
        // 两行指向同一个窗口，id 仍必须不同。
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn rejects_unsafe_or_unopenable_contributions() {
        let root = tempfile::tempdir().unwrap();
        let cases: [(&str, String); 4] = [
            (
                "window not contributed",
                manifest_with(r#""settings": [{ "label": "x", "window": "nope" }]"#),
            ),
            (
                "settings.icon must be a safe relative path",
                manifest_with(r#""settings": [{ "label": "x", "window": "main", "icon": "../secret.png" }]"#),
            ),
            (
                "menu.icon must be a safe relative path",
                manifest_with(r#""menu": { "icon": "C:\\icons\\a.png" }"#),
            ),
            (
                "menu.icon must be a safe relative path",
                manifest_with(r#""menu": { "icon": "" }"#),
            ),
        ];
        for (expected, manifest) in cases {
            let zip_path = root.path().join("bad.zip");
            make_custom_zip(&zip_path, &manifest, &[]);
            let error = install_local_at(root.path(), &zip_path, "local").err().unwrap();
            assert!(error.contains(expected), "{error} should mention {expected}");
        }
    }

    #[test]
    fn unreadable_or_oversized_icon_falls_back_to_default_instead_of_failing() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("fallback.zip");
        make_custom_zip(
            &zip_path,
            &manifest_with(
                r#"
                  "menu": { "icon": "ui/missing.png" },
                  "settings": [{ "label": "x", "window": "main", "icon": "ui/notes.txt" }]
                "#,
            ),
            &[("ui/notes.txt", b"not an icon")],
        );
        let plugin = install_local_at(root.path(), &zip_path, "local").unwrap();
        let v = view(&plugin);
        // 图标读不到或类型不支持：装得上，只是回落到宿主默认图标。
        assert_eq!(v.menu_icon, None);
        assert_eq!(v.settings_entries[0].icon, None);
    }

    #[test]
    fn oversized_icon_is_ignored() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("big.zip");
        make_custom_zip(
            &zip_path,
            &manifest_with(r#""menu": { "icon": "ui/big.png" }"#),
            &[("ui/big.png", &vec![0u8; 65 * 1024])],
        );
        let plugin = install_local_at(root.path(), &zip_path, "local").unwrap();
        assert_eq!(view(&plugin).menu_icon, None);
    }

    #[test]
    fn installs_lists_and_uninstalls() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("hello.zip");
        make_zip(&zip_path);
        let installed = install_local_at(root.path(), &zip_path, "local").unwrap();
        assert_eq!(installed.manifest.id, "com.example.hello");
        assert!(installed.root.join("ui/index.html").is_file());
        let list = list_at(root.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].manifest.version, "0.1.0");
        let data_dir = root
            .path()
            .join("plugins/com.example.hello/data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(data_dir.join("keep.txt"), b"keep").unwrap();
        uninstall_at(root.path(), "com.example.hello").unwrap();
        assert!(list_at(root.path()).unwrap().is_empty());
        assert!(data_dir.join("keep.txt").is_file());
    }

    #[test]
    fn install_records_a_file_manifest_and_detects_tampering() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("hello.zip");
        make_zip(&zip_path);
        let installed = install_local_at(root.path(), &zip_path, "local").unwrap();
        assert_eq!(installed.current.integrity, "ok");
        assert_eq!(installed.current.sha256.len(), 64);
        assert!(installed.current.zip_size > 0);
        assert!(installed
            .current
            .files
            .iter()
            .any(|file| file.path == "ui/index.html"));
        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "ok"
        );

        fs::write(installed.root.join("ui/index.html"), b"<html>changed</html>").unwrap();
        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "modified"
        );
        let current = read_current(&root.path().join("plugins/com.example.hello")).unwrap();
        assert_eq!(current.integrity, "modified");
    }

    #[test]
    fn legacy_current_without_manifest_is_backfilled_on_first_check() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("hello.zip");
        make_zip(&zip_path);
        install_local_at(root.path(), &zip_path, "local").unwrap();
        let plugin_dir = root.path().join("plugins/com.example.hello");
        let legacy = format!(
            r#"{{"version":"0.1.0","source":"local","installedAt":1,"sha256":"{}"}}"#,
            "0".repeat(64)
        );
        fs::write(plugin_dir.join("current.json"), legacy).unwrap();

        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "ok"
        );
        let current = read_current(&plugin_dir).unwrap();
        assert_eq!(current.integrity, "ok");
        assert!(!current.files.is_empty());
    }

    #[test]
    fn rejected_package_leaves_the_active_version_and_windows_state_alone() {
        let root = tempfile::tempdir().unwrap();
        let good = root.path().join("good.zip");
        make_zip(&good);
        install_local_at(root.path(), &good, "local").unwrap();

        let bad = root.path().join("bad.zip");
        let file = fs::File::create(&bad).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        zip.start_file("ui/index.html", options).unwrap();
        zip.write_all(b"<html>no manifest</html>").unwrap();
        zip.finish().unwrap();
        assert!(install_local_at(root.path(), &bad, "local").is_err());

        let plugins = list_at(root.path()).unwrap();
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].manifest.version, "0.1.0");
        let leftovers: Vec<_> = fs::read_dir(root.path().join("plugins/com.example.hello/versions"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(".staging-"))
            .collect();
        assert!(leftovers.is_empty(), "staging leftovers: {leftovers:?}");
    }

    #[test]
    fn keeps_previous_version_and_rolls_back() {
        let root = tempfile::tempdir().unwrap();
        let old_zip = root.path().join("old.zip");
        let new_zip = root.path().join("new.zip");
        make_zip_version(&old_zip, "0.1.0");
        make_zip_version(&new_zip, "0.2.0");
        install_local_at(root.path(), &old_zip, "local").unwrap();
        install_local_at(root.path(), &new_zip, "local").unwrap();

        let first_view = view(&list_at(root.path()).unwrap()[0]);
        assert_eq!(first_view.version, "0.2.0");
        assert_eq!(first_view.previous_version.as_deref(), Some("0.1.0"));

        let rolled = rollback_at(root.path(), "com.example.hello").unwrap();
        assert_eq!(rolled.manifest.version, "0.1.0");
        let second_view = view(&list_at(root.path()).unwrap()[0]);
        assert_eq!(second_view.version, "0.1.0");
        assert_eq!(second_view.previous_version.as_deref(), Some("0.2.0"));

        let rolled = rollback_at(root.path(), "com.example.hello").unwrap();
        assert_eq!(rolled.manifest.version, "0.2.0");
    }

    #[test]
    fn rejects_path_traversal_and_bad_engine() {
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("bad.zip");
        let file = fs::File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        zip.start_file("../escape.txt", options).unwrap();
        zip.write_all(b"no").unwrap();
        zip.finish().unwrap();
        assert!(install_local_at(root.path(), &zip_path, "local").is_err());
    }

    fn windows_manifest(id: &str, windows: &str) -> String {
        format!(
            r#"{{
              "schemaVersion": 1,
              "id": "{id}",
              "name": "Hello",
              "version": "0.1.0",
              "engines": {{ "pet": ">=0.1.0, <0.2.0", "api": 1 }},
              "entry": {{ "ui": "ui/index.html" }},
              "contributes": {{ "windows": [{windows}] }}
            }}"#
        )
    }

    fn install_manifest(
        root: &Path,
        zip_name: &str,
        manifest: &str,
    ) -> Result<InstalledPlugin, String> {
        let zip_path = root.join(zip_name);
        make_custom_zip(&zip_path, manifest, &[]);
        install_local_at(root, &zip_path, "local")
    }

    fn autostart_ids(id: &str, integrity: &str, manifest: &PluginManifest) -> Vec<String> {
        autostart_plan(id, integrity, manifest)
            .into_iter()
            .map(|window| window.id.clone())
            .collect()
    }

    /// An id from the real whitelist, so the tests follow the shipped list.
    fn first_official_id() -> String {
        OFFICIAL_IDS
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
            .expect("official-ids.txt lists at least one id")
            .to_string()
    }

    #[test]
    fn edge_window_installs_without_title_or_height_and_declares_autostart() {
        let root = tempfile::tempdir().unwrap();
        let plugin = install_manifest(
            root.path(),
            "edge.zip",
            &windows_manifest(
                "com.example.hello",
                r#"{ "id": "main", "title": "Main", "width": 600, "height": 400 },
                   { "id": "rail", "role": "edge", "autostart": true, "width": 480 },
                   { "id": "ticker", "role": "edge", "width": 120, "height": 10, "title": "Ticker" },
                   { "id": "quiet", "role": "edge", "autostart": false, "width": 100 }"#,
            ),
        )
        .unwrap();
        let windows = &plugin.manifest.contributes.windows;
        // edge 窗口可以不写 title 与 height：高度由宿主按工作区决定。
        assert_eq!(windows[1].title, None);
        assert_eq!(windows[1].height, None);
        assert_eq!(windows[2].title.as_deref(), Some("Ticker"));
        // 只有声明了 autostart 的 edge 窗口才随桌宠启动；普通窗口、未声明的
        // edge 窗口和显式写 false 的 edge 窗口都不算。
        let declared: Vec<&str> = plugin
            .manifest
            .autostart_declared()
            .map(|window| window.id.as_str())
            .collect();
        assert_eq!(declared, ["rail"]);
    }

    #[test]
    fn unknown_window_role_is_rejected() {
        let root = tempfile::tempdir().unwrap();
        for role in ["overlay", "Edge", "edge ", "edging"] {
            let manifest = windows_manifest(
                "com.example.hello",
                &format!(
                    r#"{{ "id": "main", "title": "Main", "width": 600, "height": 400, "role": "{role}" }}"#
                ),
            );
            let error = install_manifest(root.path(), "bad-role.zip", &manifest)
                .err()
                .unwrap_or_else(|| panic!("role {role:?} should be rejected"));
            assert!(
                error.contains(&format!("unsupported window role: {role}")),
                "{role:?}: {error}"
            );
        }
        // popup 角色与不写 role 的窗口照常可装。
        install_manifest(
            root.path(),
            "popup.zip",
            &windows_manifest(
                "com.example.hello",
                r#"{ "id": "pop", "title": "Pop", "role": "popup", "width": 232, "height": 462 },
                   { "id": "plain", "title": "Plain", "width": 300, "height": 200 }"#,
            ),
        )
        .unwrap();
    }

    #[test]
    fn autostart_is_rejected_on_any_window_that_is_not_edge() {
        let root = tempfile::tempdir().unwrap();
        let cases = [
            (
                "plain window",
                r#"{ "id": "main", "title": "Main", "width": 600, "height": 400, "autostart": true }"#,
            ),
            (
                "popup window",
                r#"{ "id": "pop", "title": "Pop", "role": "popup", "width": 232, "height": 462, "autostart": true }"#,
            ),
            (
                "explicit false",
                r#"{ "id": "main", "title": "Main", "width": 600, "height": 400, "autostart": false }"#,
            ),
        ];
        for (label, window) in cases {
            let error = install_manifest(
                root.path(),
                "bad-autostart.zip",
                &windows_manifest("com.example.hello", window),
            )
            .err()
            .unwrap_or_else(|| panic!("{label} should be rejected"));
            assert!(
                error.contains("window autostart is only allowed with role edge"),
                "{label}: {error}"
            );
        }
    }

    #[test]
    fn edge_window_width_must_be_a_positive_number() {
        let root = tempfile::tempdir().unwrap();
        let cases = [
            (
                "zero",
                r#"{ "id": "rail", "role": "edge", "width": 0 }"#,
                "edge window width must be greater than zero",
            ),
            (
                "negative",
                r#"{ "id": "rail", "role": "edge", "width": -480 }"#,
                "edge window width must be greater than zero",
            ),
            ("missing", r#"{ "id": "rail", "role": "edge" }"#, "missing field `width`"),
        ];
        for (label, window, expected) in cases {
            let error = install_manifest(
                root.path(),
                "bad-width.zip",
                &windows_manifest("com.example.hello", window),
            )
            .err()
            .unwrap_or_else(|| panic!("{label} width should be rejected"));
            assert!(error.contains(expected), "{label}: {error}");
        }
    }

    #[test]
    fn ordinary_windows_still_require_title_and_height() {
        let root = tempfile::tempdir().unwrap();
        let no_height = install_manifest(
            root.path(),
            "no-height.zip",
            &windows_manifest("com.example.hello", r#"{ "id": "main", "title": "Main", "width": 600 }"#),
        )
        .err()
        .unwrap();
        assert!(no_height.contains("window height is required"), "{no_height}");
        let no_title = install_manifest(
            root.path(),
            "no-title.zip",
            &windows_manifest("com.example.hello", r#"{ "id": "main", "width": 600, "height": 400 }"#),
        )
        .err()
        .unwrap();
        assert!(no_title.contains("window title is required"), "{no_title}");
    }

    #[test]
    fn autostart_needs_an_official_id_and_a_clean_file_manifest() {
        let root = tempfile::tempdir().unwrap();
        let rail = r#"{ "id": "rail", "role": "edge", "autostart": true, "width": 480 }"#;

        // 非官方插件：装得上，但声明了 autostart 的窗口也不会自启动。
        let local = install_manifest(
            root.path(),
            "local.zip",
            &windows_manifest("com.example.hello", rail),
        )
        .unwrap();
        assert_eq!(local.manifest.autostart_declared().count(), 1);
        assert!(autostart_plan("com.example.hello", "ok", &local.manifest).is_empty());

        // 官方插件 + 完整性 ok：自启动的就是声明的那个窗口。
        let official_id = first_official_id();
        install_manifest(
            root.path(),
            "official.zip",
            &windows_manifest(&official_id, rail),
        )
        .unwrap();
        assert_eq!(check_integrity_at(root.path(), &official_id).unwrap(), "ok");
        let installed = list_at(root.path()).unwrap();
        let official = installed
            .iter()
            .find(|plugin| plugin.manifest.id == official_id)
            .unwrap();
        assert_eq!(
            autostart_ids(&official_id, "ok", &official.manifest),
            ["rail"]
        );
        // 白名单按完整 id 匹配，前缀相同的 id 不算官方。
        assert!(!autostart_permitted(&format!("{official_id}x"), "ok"));

        // 文件被改动后完整性变为 modified：不再自启动。
        fs::write(official.root.join("ui/index.html"), b"<html>changed</html>").unwrap();
        let status = check_integrity_at(root.path(), &official_id).unwrap();
        assert_eq!(status, "modified");
        assert!(autostart_ids(&official_id, &status, &official.manifest).is_empty());
        // 还没有文件清单的旧安装（unknown）同样不自启动。
        assert!(autostart_ids(&official_id, "unknown", &official.manifest).is_empty());
    }

    /// A verdict only describes the files it was made on. Repairing a plugin
    /// puts the same package back (same hash), and it must count as intact
    /// again for whoever asks next, in the same pet session.
    #[test]
    fn reinstalling_the_same_package_clears_a_modified_verdict() {
        let root = tempfile::tempdir().unwrap();
        let official_id = first_official_id();
        let manifest = windows_manifest(
            &official_id,
            r#"{ "id": "rail", "role": "edge", "autostart": true, "width": 480 }"#,
        );
        let zip_path = root.path().join("official.zip");
        make_custom_zip(&zip_path, &manifest, &[]);
        let first = install_local_at(root.path(), &zip_path, "official").unwrap();
        let intact = check_integrity_at(root.path(), &official_id).unwrap();
        assert_eq!(intact, "ok");
        assert_eq!(autostart_ids(&official_id, &intact, &first.manifest), ["rail"]);

        // 文件被改动：按现在的文件，自启动被拒。
        fs::write(first.root.join("ui/index.html"), b"<html>changed</html>").unwrap();
        let modified = check_integrity_at(root.path(), &official_id).unwrap();
        assert_eq!(modified, "modified");
        assert!(autostart_ids(&official_id, &modified, &first.manifest).is_empty());

        // 同一个包装回去（商店的「修复安装」）：包哈希没变，判定按现在的文件重新给出。
        let again = install_local_at(root.path(), &zip_path, "official").unwrap();
        assert_eq!(again.current.sha256, first.current.sha256);
        let repaired = check_integrity_at(root.path(), &official_id).unwrap();
        assert_eq!(repaired, "ok");
        assert_eq!(autostart_ids(&official_id, &repaired, &again.manifest), ["rail"]);
    }

    fn install_version(root: &Path, version: &str) {
        let zip_path = root.join(format!("hello-{version}.zip"));
        make_zip_version(&zip_path, version);
        install_local_at(root, &zip_path, "local").unwrap();
    }

    fn version_dir_names(plugin_dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(plugin_dir.join("versions"))
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry
                    .file_type()
                    .map(|kind| kind.is_dir())
                    .unwrap_or(false)
            })
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn install_prunes_older_versions_and_keeps_rollback_working() {
        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");

        let plugin_dir = root.path().join("plugins/com.example.hello");
        assert_eq!(version_dir_names(&plugin_dir), ["0.2.0", "0.3.0"]);
        let listed = list_at(root.path()).unwrap();
        assert_eq!(listed[0].manifest.version, "0.3.0");
        assert_eq!(view(&listed[0]).previous_version.as_deref(), Some("0.2.0"));

        let rolled = rollback_at(root.path(), "com.example.hello").unwrap();
        assert_eq!(rolled.manifest.version, "0.2.0");
        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "ok"
        );
        let listed = list_at(root.path()).unwrap();
        assert_eq!(listed[0].manifest.version, "0.2.0");
        assert_eq!(view(&listed[0]).previous_version.as_deref(), Some("0.3.0"));
    }

    #[test]
    fn prune_keeps_staging_data_and_logs_and_removes_stale_backups() {
        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");

        let plugin_dir = root.path().join("plugins/com.example.hello");
        let versions = plugin_dir.join("versions");
        fs::create_dir_all(versions.join(".old-0.3.0-42")).unwrap();
        fs::write(versions.join(".old-0.3.0-42/stale.txt"), b"old").unwrap();
        fs::create_dir_all(versions.join(".bak-0.2.0-7")).unwrap();
        fs::write(versions.join(".bak-0.2.0-7/stale.txt"), b"bak").unwrap();
        fs::create_dir_all(versions.join(".staging-123-1")).unwrap();
        fs::write(versions.join(".staging-123-1/plugin.json"), b"{}").unwrap();
        fs::create_dir_all(plugin_dir.join("data")).unwrap();
        fs::write(plugin_dir.join("data/state.db"), b"data").unwrap();
        fs::create_dir_all(plugin_dir.join("logs")).unwrap();
        fs::write(plugin_dir.join("logs/sidecar.log"), b"log").unwrap();

        prune_versions_at(&plugin_dir);

        assert_eq!(
            version_dir_names(&plugin_dir),
            [".staging-123-1", "0.2.0", "0.3.0"]
        );
        assert!(plugin_dir.join("data/state.db").is_file());
        assert!(plugin_dir.join("logs/sidecar.log").is_file());
        assert_eq!(read_current(&plugin_dir).unwrap().version, "0.3.0");
        assert_eq!(read_previous(&plugin_dir).unwrap().version, "0.2.0");
    }

    #[test]
    fn prune_without_previous_keeps_only_current() {
        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        let plugin_dir = root.path().join("plugins/com.example.hello");
        fs::create_dir_all(plugin_dir.join("versions/0.0.9")).unwrap();
        assert_eq!(version_dir_names(&plugin_dir), ["0.0.9", "0.1.0"]);

        prune_versions_at(&plugin_dir);
        assert_eq!(version_dir_names(&plugin_dir), ["0.1.0"]);

        install_version(root.path(), "0.2.0");
        fs::remove_file(plugin_dir.join("previous.json")).unwrap();
        assert_eq!(version_dir_names(&plugin_dir), ["0.1.0", "0.2.0"]);

        prune_versions_at(&plugin_dir);
        assert_eq!(version_dir_names(&plugin_dir), ["0.2.0"]);
        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "ok"
        );
    }

    #[test]
    fn prune_leaves_versions_alone_when_current_is_missing() {
        let root = tempfile::tempdir().unwrap();
        let plugin_dir = root.path().join("plugins/com.example.hello");
        fs::create_dir_all(plugin_dir.join("versions/0.1.0")).unwrap();
        fs::create_dir_all(plugin_dir.join("versions/0.9.0")).unwrap();

        prune_versions_at(&plugin_dir);

        assert_eq!(version_dir_names(&plugin_dir), ["0.1.0", "0.9.0"]);
    }

    #[test]
    fn prune_all_versions_cleans_each_plugin_directory() {
        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");
        let second_id = "com.example.world";
        let manifest = windows_manifest(
            second_id,
            r#"{ "id": "main", "title": "Main", "width": 600, "height": 400 }"#,
        );
        install_manifest(root.path(), "world-1.zip", &manifest).unwrap();
        let second_zip = root.path().join("world-2.zip");
        make_custom_zip(
            &second_zip,
            &manifest.replace("\"0.1.0\"", "\"0.2.0\""),
            &[],
        );
        install_local_at(root.path(), &second_zip, "local").unwrap();
        let world_dir = root.path().join("plugins").join(second_id);
        fs::create_dir_all(world_dir.join("versions/0.0.1")).unwrap();

        let failures = prune_all_versions_at(root.path());

        assert!(failures.is_empty(), "{failures:?}");
        let hello_dir = root.path().join("plugins/com.example.hello");
        assert_eq!(version_dir_names(&hello_dir), ["0.2.0", "0.3.0"]);
        assert_eq!(version_dir_names(&world_dir), ["0.1.0", "0.2.0"]);
    }

    #[test]
    fn prune_preserves_recovery_backup_when_current_directory_is_missing() {
        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");
        let plugin_dir = root.path().join("plugins/com.example.hello");
        let versions = plugin_dir.join("versions");
        // Simulate a crash after the active version was moved aside and before
        // the staged version took its place.
        fs::rename(
            versions.join("0.3.0"),
            versions.join(".old-0.3.0-999"),
        )
        .unwrap();
        fs::create_dir_all(versions.join("0.1.0")).unwrap();
        fs::create_dir_all(versions.join(".bak-0.1.0-7")).unwrap();

        prune_versions_at(&plugin_dir);

        assert_eq!(
            version_dir_names(&plugin_dir),
            [".old-0.3.0-999", "0.2.0"]
        );
        let listed = list_at(root.path()).unwrap();
        assert_eq!(listed[0].manifest.version, "0.3.0");
        assert_eq!(version_dir_names(&plugin_dir), ["0.2.0", "0.3.0"]);
        assert_eq!(
            check_integrity_at(root.path(), "com.example.hello").unwrap(),
            "ok"
        );
    }

    #[cfg(windows)]
    #[test]
    fn install_prunes_other_versions_when_stale_directory_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;

        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");
        let plugin_dir = root.path().join("plugins/com.example.hello");
        let locked = plugin_dir.join("versions/.bak-locked-1");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join("stale.txt"), b"stale").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(locked.join("stale.txt"))
            .unwrap();

        let zip_path = root.path().join("hello-0.4.0.zip");
        make_zip_version(&zip_path, "0.4.0");
        let installed = install_local_at(root.path(), &zip_path, "local").unwrap();

        assert_eq!(installed.manifest.version, "0.4.0");
        assert_eq!(
            version_dir_names(&plugin_dir),
            [".bak-locked-1", "0.3.0", "0.4.0"]
        );
        let listed = list_at(root.path()).unwrap();
        assert_eq!(listed[0].manifest.version, "0.4.0");
        drop(lock);

        prune_versions_at(&plugin_dir);
        assert_eq!(version_dir_names(&plugin_dir), ["0.3.0", "0.4.0"]);
    }

    #[cfg(windows)]
    #[test]
    fn prune_skips_a_locked_history_directory_without_failing() {
        use std::os::windows::fs::OpenOptionsExt;

        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        install_version(root.path(), "0.3.0");
        let plugin_dir = root.path().join("plugins/com.example.hello");
        let locked = plugin_dir.join("versions/0.1.0");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join("stale.txt"), b"stale").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(locked.join("stale.txt"))
            .unwrap();

        let failures = prune_versions_at(&plugin_dir);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("0.1.0"), "{failures:?}");
        assert!(locked.is_dir());
        assert_eq!(version_dir_names(&plugin_dir), ["0.1.0", "0.2.0", "0.3.0"]);
        drop(lock);

        let failures = prune_versions_at(&plugin_dir);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(version_dir_names(&plugin_dir), ["0.2.0", "0.3.0"]);
    }

    #[cfg(windows)]
    #[test]
    fn commit_logs_prune_failure_and_still_installs() {
        use std::os::windows::fs::OpenOptionsExt;

        let root = tempfile::tempdir().unwrap();
        install_version(root.path(), "0.1.0");
        install_version(root.path(), "0.2.0");
        let plugin_dir = root.path().join("plugins/com.example.hello");
        let locked = plugin_dir.join("versions/0.1.0");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join("stale.txt"), b"stale").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(locked.join("stale.txt"))
            .unwrap();

        let zip_path = root.path().join("hello-0.3.0.zip");
        make_zip_version(&zip_path, "0.3.0");
        let bytes = fs::read(&zip_path).unwrap();
        let staged = stage_bytes(root.path(), &bytes).unwrap();
        let mut logged = Vec::new();
        let installed = commit_staged_with_log(staged, "local", |failure| {
            logged.push(failure.to_string());
        })
        .unwrap();

        assert_eq!(installed.manifest.version, "0.3.0");
        assert_eq!(logged.len(), 1, "logged: {logged:?}");
        assert!(logged[0].contains("0.1.0"), "logged: {logged:?}");
        assert!(logged[0].contains(": "), "logged: {logged:?}");
        assert!(locked.is_dir());
        drop(lock);
    }
}
