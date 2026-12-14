// 控制台：一个普通插件窗口。它只通过 plugin_rpc 让宿主打开贴边窗口，
// 然后把「自己是不是还是活动窗口」画出来。
// 桌宠启动和右键点击都会激活桌宠自己的窗口，用别的窗口判断不了「贴边窗口抢没抢焦点」；
// 在这里点输入框、点按钮，全程不碰桌宠。
// 它还用来验证「只有贴边窗口能上报区域」：从这里调 window.setRegions 必须被拒绝。

const invoke = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke
const token = window.__PLUGIN_TOKEN__
const out = document.getElementById('out')

const state = { focus: 0, blur: 0, last: '(还没点按钮)', regions: '(还没点按钮)' }

function describe(error) {
  if (typeof error === 'string') return error
  try {
    return JSON.stringify(error)
  } catch {
    return String(error)
  }
}

function render() {
  out.textContent = [
    `窗口活动（document.hasFocus）: ${document.hasFocus() ? '是' : '否'}`,
    `获得焦点事件: ${state.focus} 次   失焦事件: ${state.blur} 次`,
    `最近一次 window.open: ${state.last}`,
    `最近一次 window.setRegions（本窗口不是贴边窗口）: ${state.regions}`,
  ].join('\n')
}

document.getElementById('open').addEventListener('click', async () => {
  try {
    const result = await invoke('plugin_rpc', {
      token,
      method: 'window.open',
      params: { windowId: 'rail' },
    })
    state.last = describe(result)
  } catch (error) {
    state.last = `失败: ${describe(error)}`
  }
  render()
})

document.getElementById('regions').addEventListener('click', async () => {
  // 参数本身是合法的：被拒绝只能是因为调用者是普通窗口。
  try {
    const result = await invoke('plugin_rpc', {
      token,
      method: 'window.setRegions',
      params: { interactive: [{ id: 'pad', x: 0, y: 0, width: 10, height: 10 }], hover: [] },
    })
    state.regions = describe(result)
  } catch (error) {
    state.regions = `失败: ${describe(error)}`
  }
  render()
})

window.addEventListener('focus', () => { state.focus += 1; render() })
window.addEventListener('blur', () => { state.blur += 1; render() })
setInterval(render, 250)
render()
