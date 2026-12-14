// 贴边窗口探针：把宿主给这个窗口的实际状态画出来。
// 它只通过 plugin_rpc 与宿主通信，没有侧车。
// 页面一加载就上报两组区域（window.setRegions），坐标直接取自 getBoundingClientRect()：
//   interactive —— 左下角一整块「交互矩形」：光标在里面时窗口接收鼠标，按钮能点、能按住拖；
//   hover       —— 右上角一个「悬停矩形」：宿主报告光标进出（pluginhover），点击仍然穿透。
// 面板上的数字用来对照宿主的行为，见仓库 spikes/edge-window-plugin/README.md。

const invoke = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke
const token = window.__PLUGIN_TOKEN__
const out = document.getElementById('out')
const pad = document.getElementById('pad')
const press = document.getElementById('press')
const hoverZone = document.getElementById('hover-zone')

const counts = {
  focus: 0,
  blur: 0,
  pointer: 0,
  moves: 0,
  key: 0,
  clicks: 0,
  pressedMoves: 0,
  pressedMovesOutside: 0,
  releases: 0,
  hover: 0,
}
const info = { plugin: null, ping: null, regions: '(还没上报)', hover: '(还没收到)' }
// 交互矩形上一次上报时的位置：判断按住后的移动是不是已经出了矩形。
let padRect = null

function describe(value) {
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value)
  } catch {
    return String(value)
  }
}

function geometry() {
  const ratio = window.devicePixelRatio
  return {
    inner: `${window.innerWidth} x ${window.innerHeight} css px`,
    physical: `${Math.round(window.innerWidth * ratio)} x ${Math.round(window.innerHeight * ratio)} px`,
    devicePixelRatio: ratio,
    screenXY: `${window.screenX}, ${window.screenY}`,
    hasFocus: document.hasFocus(),
    visibility: document.visibilityState,
  }
}

function render() {
  const lines = [
    JSON.stringify(geometry(), null, 1),
    '',
    `focus 事件: ${counts.focus} 次   blur 事件: ${counts.blur} 次`,
    `收到的鼠标按下/点击/滚轮事件: ${counts.pointer} 次   鼠标移动事件: ${counts.moves} 次`,
    `键盘事件: ${counts.key} 次`,
    '',
    `按钮 click: ${counts.clicks} 次   松开: ${counts.releases} 次`,
    `按住后收到的移动: ${counts.pressedMoves} 次，其中已经拖出交互矩形: ${counts.pressedMovesOutside} 次`,
    `pluginhover 事件: ${counts.hover} 次   最近一次: ${info.hover}`,
    `最近一次 window.setRegions: ${info.regions}`,
    '',
    `plugin.info: ${info.plugin ? `${info.plugin.id} v${info.plugin.version}` : '(未返回)'}`,
    `ping: ${info.ping ? 'ok' : '(未返回)'}`,
  ]
  if (info.error) lines.push(`RPC 错误: ${info.error}`)
  out.textContent = lines.join('\n')
}

async function probe() {
  try {
    const ping = await invoke('plugin_rpc', { token, method: 'ping', params: null })
    info.ping = ping && ping.ok
    info.plugin = await invoke('plugin_rpc', { token, method: 'plugin.info', params: null })
  } catch (error) {
    info.error = typeof error === 'string' ? error : JSON.stringify(error)
  }
  render()
}

function reportedRect(element, id) {
  const { x, y, width, height } = element.getBoundingClientRect()
  return { id, x, y, width, height }
}

async function setRegions(note, params) {
  try {
    const result = await invoke('plugin_rpc', { token, method: 'window.setRegions', params })
    info.regions = `${note}: ${describe(result)}`
  } catch (error) {
    info.regions = `${note}: 失败: ${describe(error)}`
  }
  render()
}

// 每次布局变化都整体重报：交互矩形贴在窗口底部，窗口高度变了它就跟着动。
function reportRegions() {
  padRect = pad.getBoundingClientRect()
  return setRegions('交互矩形 + 悬停矩形', {
    interactive: [reportedRect(pad, 'pad')],
    hover: [reportedRect(hoverZone, 'corner')],
  })
}

function insidePad(x, y) {
  return !!padRect && x >= padRect.left && x < padRect.right && y >= padRect.top && y < padRect.bottom
}

// ---- 交互矩形里的读数 -------------------------------------------------------

press.addEventListener('click', () => {
  counts.clicks += 1
  render()
})
press.addEventListener('pointerdown', (event) => {
  // 捕获指针：按住以后即使指针离开按钮，移动和松开也仍然派发给它。
  try {
    press.setPointerCapture(event.pointerId)
  } catch {
    // 没有指针捕获也不影响计数：只要窗口还在收鼠标，事件照样到达 window。
  }
})
window.addEventListener('pointermove', (event) => {
  counts.moves += 1
  if (event.buttons & 1) {
    counts.pressedMoves += 1
    if (!insidePad(event.clientX, event.clientY)) counts.pressedMovesOutside += 1
  }
}, { passive: true })
window.addEventListener('pointerup', () => {
  counts.releases += 1
  render()
})

// ---- 悬停矩形 ---------------------------------------------------------------

// 窗口穿透时页面收不到鼠标事件，光标进出只能靠宿主派发的 pluginhover。
window.addEventListener('pluginhover', (event) => {
  counts.hover += 1
  info.hover = describe(event.detail)
  const detail = event.detail || {}
  if (detail.id === 'corner') hoverZone.classList.toggle('is-inside', detail.inside === true)
  render()
})

// ---- 参数校验 ---------------------------------------------------------------

// 被拒绝的调用不该动到上一次上报的区域：点完这两个按钮，交互矩形必须仍然可点。
document.getElementById('bad-negative').addEventListener('click', () => {
  setRegions('负宽度（应被拒绝）', {
    interactive: [{ id: 'pad', x: 0, y: 0, width: -1, height: 10 }],
    hover: [],
  })
})
document.getElementById('bad-missing').addEventListener('click', () => {
  setRegions('缺字段（应被拒绝）', {
    interactive: [{ id: 'pad', x: 0, y: 0, height: 10 }],
    hover: [],
  })
})
document.getElementById('report-again').addEventListener('click', reportRegions)

// ---- 全窗口计数与启动 -------------------------------------------------------

window.addEventListener('focus', () => {
  counts.focus += 1
  render()
})
window.addEventListener('blur', () => {
  counts.blur += 1
  render()
})
// 按下、点击、滚轮的计数只在光标位于交互矩形（或按住期间）时才会增加；
// 光标在别处时窗口是穿透的，这些计数应该一动不动。
for (const type of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'wheel']) {
  window.addEventListener(type, () => {
    counts.pointer += 1
    render()
  }, { capture: true, passive: true })
}
for (const type of ['keydown', 'keyup']) {
  window.addEventListener(type, () => {
    counts.key += 1
    render()
  }, { capture: true, passive: true })
}
window.addEventListener('resize', () => {
  reportRegions()
  render()
})
document.addEventListener('visibilitychange', render)

setInterval(render, 500)
reportRegions()
probe()
