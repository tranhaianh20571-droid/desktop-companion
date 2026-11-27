const invoke = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke
const token = window.__PLUGIN_TOKEN__
const windowId = window.__PLUGIN_WINDOW_ID__

const log = document.getElementById('log')

function show(label, value) {
  const line = `${label}: ${typeof value === 'string' ? value : JSON.stringify(value)}`
  log.textContent = `${line}\n${log.textContent}`.slice(0, 4000)
}

async function rpc(method, params) {
  if (!invoke) throw new Error('Tauri bridge unavailable')
  return invoke('plugin_rpc', { token, method, params })
}

async function sidecarCall(endpointId, params) {
  return rpc('sidecar.call', { endpointId, params })
}

const handlers = {
  async ping() {
    return rpc('ping')
  },
  async info() {
    return rpc('plugin.info')
  },
  async health() {
    return rpc('sidecar.health')
  },
  async echo() {
    return sidecarCall('echo', { from: windowId, at: Date.now() })
  },
  async slow() {
    return sidecarCall('slow', { delay: 5 })
  },
  async restart() {
    return rpc('sidecar.restart')
  },
  async second() {
    return rpc('window.open', { windowId: 'second' })
  },
  async close() {
    return rpc('window.close')
  },
}

document.getElementById('actions').addEventListener('click', async (event) => {
  const button = event.target.closest('button[data-method]')
  if (!button) return
  const name = button.dataset.method
  button.disabled = true
  try {
    show(name, await handlers[name]())
  } catch (error) {
    let detail = String(error)
    try {
      detail = JSON.parse(detail)
    } catch {
      // Keep the raw string; old hosts return plain text.
    }
    show(`${name} 失败`, detail)
  } finally {
    button.disabled = false
  }
})
