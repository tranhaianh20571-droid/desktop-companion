use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

struct SpikeState {
    token: String,
}

#[derive(Serialize)]
struct RpcReply {
    ok: bool,
    plugin_id: String,
    method: String,
}

#[tauri::command]
fn plugin_rpc(window: WebviewWindow, token: String, method: String) -> Result<RpcReply, String> {
    let label = window.label().to_string();
    if !label.starts_with("plugin-") {
        return Err(format!("plugin_rpc called from non-plugin window: {label}"));
    }
    let state = window.state::<SpikeState>();
    if token != state.token {
        return Err("invalid session token".into());
    }
    Ok(RpcReply {
        ok: true,
        plugin_id: "com.desktopcompanion.spike".into(),
        method,
    })
}

#[tauri::command]
fn quit_app() -> Result<&'static str, String> {
    Ok("quit_app allowed")
}

#[tauri::command]
fn get_app_config() -> serde_json::Value {
    serde_json::json!({ "spike": true })
}

const LABEL: &str = "plugin-6f1c2a9b4d7e-spike";

fn report_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spike-report.json")
}

fn main() {
    let token = format!("spike-token-{}", std::process::id());
    let token_for_state = token.clone();
    let token_for_init = token;

    tauri::Builder::default()
        .manage(SpikeState {
            token: token_for_state,
        })
        .register_uri_scheme_protocol("plugin", move |_ctx, request| {
            let path = request.uri().path();
            if request.method() == http::Method::POST && path == "/__spike_report" {
                let _ = fs::write(report_path(), request.body());
                return http::Response::builder()
                    .status(200)
                    .header("content-type", "text/plain")
                    .body(b"ok".to_vec())
                    .unwrap();
            }
            if request.method() == http::Method::GET && (path == "/" || path == "/index.html") {
                return http::Response::builder()
                    .status(200)
                    .header("content-type", "text/html; charset=utf-8")
                    .body(PAGE.as_bytes().to_vec())
                    .unwrap();
            }
            http::Response::builder()
                .status(404)
                .body(Vec::new())
                .unwrap()
        })
        .setup(move |app| {
            let init = format!("window.__PLUGIN_TOKEN__ = {:?};", token_for_init);
            let url: tauri::Url = "http://plugin.localhost/index.html".parse().unwrap();
            WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
                .title("Plugin Isolation Spike")
                .inner_size(820.0, 680.0)
                .initialization_script(&init)
                .on_navigation(|url| url.host_str() == Some("plugin.localhost"))
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            plugin_rpc,
            quit_app,
            get_app_config
        ])
        .run(tauri::generate_context!())
        .expect("plugin isolation spike failed");
}

const PAGE: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<title>Plugin Isolation Spike</title>
<style>
  body { font: 14px/1.5 "Microsoft YaHei", sans-serif; margin: 20px; background: #f7f9fc; color: #172033; }
  h1 { font-size: 18px; margin: 0 0 8px; }
  .hint { color: #5a697e; margin-bottom: 12px; }
  pre { background: #fff; border: 1px solid #dce5f0; border-radius: 8px; padding: 12px; overflow: auto; }
</style>
</head>
<body>
<h1>Plugin Isolation Spike</h1>
<p class="hint">独立 webview + http://plugin.localhost + AppManifest ACL + 会话令牌 + 导航守卫</p>
<pre id="out">running…</pre>
<script>
(async () => {
  const out = document.getElementById('out');
  const invoke = (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke)
    || (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
  const results = {};

  const attempt = async (name, cmd, args) => {
    if (!invoke) {
      results[name] = { ok: false, error: 'invoke unavailable' };
      return;
    }
    try {
      results[name] = { ok: true, value: await invoke(cmd, args || {}) };
    } catch (e) {
      results[name] = { ok: false, error: String(e) };
    }
  };

  const post = async (report) => {
    try {
      await fetch('/__spike_report', { method: 'POST', body: JSON.stringify(report) });
    } catch (e) {
      results.report_error = String(e);
    }
  };

  results.token = {
    ok: !!window.__PLUGIN_TOKEN__,
    value: window.__PLUGIN_TOKEN__ ? 'present' : 'missing'
  };

  await attempt('plugin_rpc_valid', 'plugin_rpc', { token: window.__PLUGIN_TOKEN__, method: 'ping' });
  await attempt('plugin_rpc_bad_token', 'plugin_rpc', { token: 'wrong-token', method: 'ping' });
  await attempt('quit_app', 'quit_app');
  await attempt('get_app_config', 'get_app_config');

  const before = location.href;
  await post({
    when: new Date().toISOString(),
    phase: 'before_navigation',
    tokenPresent: !!window.__PLUGIN_TOKEN__,
    href: before,
    results
  });

  location.href = 'https://example.com/';
  await new Promise((resolve) => setTimeout(resolve, 700));

  results.navigation_guard = {
    ok: location.hostname === 'plugin.localhost',
    value: location.href,
    before
  };

  const report = {
    when: new Date().toISOString(),
    phase: 'final',
    tokenPresent: !!window.__PLUGIN_TOKEN__,
    href: location.href,
    results
  };
  out.textContent = JSON.stringify(report, null, 2);
  await post(report);
})();
</script>
</body>
</html>
"#;
