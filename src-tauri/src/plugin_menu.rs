use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// Event sent to the pet webview after a plugin changes its menu contribution.
pub const MENU_CHANGED_EVENT: &str = "plugin-menu-changed";

/// Runtime menu visibility, keyed by plugin id. The manifest value is the
/// fallback, so a new host process always starts from the packaged default.
#[derive(Default)]
pub struct MenuVisibilityState(pub Mutex<HashMap<String, bool>>);

impl MenuVisibilityState {
    pub fn hidden(&self, plugin_id: &str, manifest_hidden: bool) -> bool {
        self.0
            .lock()
            .ok()
            .and_then(|visibility| visibility.get(plugin_id).copied())
            .unwrap_or(manifest_hidden)
    }

    /// Apply `menu.setVisible` for one plugin. Returns the new visible state.
    pub fn set_visible(
        &self,
        plugin_id: &str,
        params: Option<&Value>,
    ) -> Result<bool, String> {
        let visible = parse_visible(params)?;
        let mut visibility = self.0.lock().map_err(|_| "plugin menu state poisoned")?;
        visibility.insert(plugin_id.to_string(), !visible);
        Ok(visible)
    }

    /// Force a plugin's menu entry back to visible when it is currently
    /// hidden, whether hidden by its manifest default or by `menu.setVisible`.
    /// Returns true only when the stored state changed, so callers can skip
    /// broadcasting an unchanged value.
    pub fn restore_visible_if_hidden(&self, plugin_id: &str, manifest_hidden: bool) -> bool {
        let Ok(mut visibility) = self.0.lock() else {
            return false;
        };
        let currently_hidden = visibility
            .get(plugin_id)
            .copied()
            .unwrap_or(manifest_hidden);
        if !currently_hidden {
            return false;
        }
        visibility.insert(plugin_id.to_string(), false);
        true
    }

    pub fn remove(&self, plugin_id: &str) {
        if let Ok(mut visibility) = self.0.lock() {
            visibility.remove(plugin_id);
        }
    }
}

fn parse_visible(params: Option<&Value>) -> Result<bool, String> {
    let params = params.ok_or("menu.setVisible requires params")?;
    let fields = params
        .as_object()
        .ok_or("menu.setVisible params must be an object")?;
    fields
        .get("visible")
        .and_then(Value::as_bool)
        .ok_or_else(|| "menu.setVisible requires boolean visible".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn runtime_visibility_is_per_plugin_and_resets_with_the_process() {
        let menus = MenuVisibilityState::default();
        assert!(menus.hidden("a", true));
        assert!(!menus.hidden("b", false));

        assert!(menus.set_visible("a", Some(&json!({ "visible": true }))).unwrap());
        assert!(!menus.hidden("a", true));
        // Changing A must not reveal B, which still uses its manifest default.
        assert!(menus.hidden("b", true));

        assert!(!menus.set_visible("a", Some(&json!({ "visible": false }))).unwrap());
        assert!(menus.hidden("a", false));

        let restarted = MenuVisibilityState::default();
        assert!(!restarted.hidden("a", false));
    }

    #[test]
    fn invalid_visibility_params_leave_the_previous_value_unchanged() {
        let menus = MenuVisibilityState::default();
        menus
            .set_visible("a", Some(&json!({ "visible": true })))
            .unwrap();
        for params in [
            None,
            Some(json!(null)),
            Some(json!({})),
            Some(json!({ "visible": "true" })),
            Some(json!({ "visible": 1 })),
        ] {
            assert!(menus.set_visible("a", params.as_ref()).is_err());
            assert!(!menus.hidden("a", true));
        }
    }

    #[test]
    fn removing_a_plugin_restores_manifest_defaults() {
        let menus = MenuVisibilityState::default();
        menus
            .set_visible("a", Some(&json!({ "visible": true })))
            .unwrap();
        menus.remove("a");
        assert!(menus.hidden("a", true));
    }

    #[test]
    fn restore_visible_if_hidden_reveals_manifest_default_hidden() {
        let menus = MenuVisibilityState::default();
        assert!(menus.restore_visible_if_hidden("a", true));
        assert!(!menus.hidden("a", true));
        // A second restore is a no-op; no duplicate menu-changed broadcast.
        assert!(!menus.restore_visible_if_hidden("a", true));
    }

    #[test]
    fn restore_visible_if_hidden_reveals_runtime_hidden() {
        let menus = MenuVisibilityState::default();
        menus
            .set_visible("a", Some(&json!({ "visible": false })))
            .unwrap();
        assert!(menus.hidden("a", false));
        assert!(menus.restore_visible_if_hidden("a", false));
        assert!(!menus.hidden("a", false));
        assert!(!menus.restore_visible_if_hidden("a", false));
    }

    #[test]
    fn restore_visible_if_hidden_leaves_visible_plugins_untouched() {
        let menus = MenuVisibilityState::default();
        // Manifest-visible plugin without any runtime override.
        assert!(!menus.restore_visible_if_hidden("a", false));
        assert!(!menus.hidden("a", false));
        // No runtime entry was written, so the manifest default still applies.
        assert!(menus.hidden("a", true));

        // Runtime-visible plugin whose manifest default is hidden.
        menus
            .set_visible("b", Some(&json!({ "visible": true })))
            .unwrap();
        assert!(!menus.restore_visible_if_hidden("b", true));
        assert!(!menus.hidden("b", true));
    }
}
