(async () => {
  const out = document.getElementById('out');
  const invoke = (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke)
    || (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);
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
      await fetch('/__p3_report', { method: 'POST', body: JSON.stringify(report) });
    } catch (e) {
      results.report_error = String(e);
    }
  };

  results.token = {
    ok: !!window.__PLUGIN_TOKEN__,
    value: window.__PLUGIN_TOKEN__ ? 'present' : 'missing'
  };

  await attempt('plugin_info', 'plugin_rpc', { token: window.__PLUGIN_TOKEN__, method: 'plugin.info' });
  await attempt('plugin_rpc_valid', 'plugin_rpc', { token: window.__PLUGIN_TOKEN__, method: 'ping' });
  await attempt('plugin_rpc_bad_token', 'plugin_rpc', { token: 'wrong-token', method: 'ping' });
  await attempt('quit_app', 'quit_app');
  await attempt('get_app_config', 'get_app_config');
  await attempt('sidecar_status', 'plugin_rpc', { token: window.__PLUGIN_TOKEN__, method: 'sidecar.status' });
  await attempt('sidecar_health', 'plugin_rpc', { token: window.__PLUGIN_TOKEN__, method: 'sidecar.health' });

  const before = location.href;
  await post({
    when: new Date().toISOString(),
    phase: 'before_navigation',
    tokenPresent: !!window.__PLUGIN_TOKEN__,
    href: before,
    results
  });

  location.href = 'https://example.com/';
  await new Promise((resolve) => setTimeout(resolve, 800));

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
