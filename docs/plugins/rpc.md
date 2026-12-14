# RPC 契约

插件页面只有一个宿主通道：

```js
window.__TAURI_INTERNALS__.invoke('plugin_rpc', { token, method, params })
```

- `token` 来自宿主注入的 `window.__PLUGIN_TOKEN__`，与插件窗口绑定；换窗口或重装后失效。
- `window.__PLUGIN_WINDOW_ID__` 是当前窗口 id；`window.__PLUGIN_ID__` 是插件 id。
- 页面 origin 为 `http://plugin.localhost/<pluginId>/<windowId>/...`，只能加载本插件包内资源。

## 方法

| 方法 | 参数 | 返回 |
|---|---|---|
| `ping` | 任意 | `{ ok:true, plugin_id, method, params }`，用于连通性检查。 |
| `plugin.info` | 无 | 当前插件的 `PluginView`（id/name/version/source/integrity/windows/menu/settings 等）。 |
| `window.open` | `{ windowId }` | `{ ok:true, queued:true, windowId }`；窗口在 IPC 返回后创建。窗口必须已在清单声明。指向已打开窗口时，该窗口收到 `pluginactivate`，`detail.source` 为 `"window.open"`。 |
| `window.close` | 无 | `{ ok:true }`；关闭当前窗口。 |
| `menu.setVisible` | `{ visible: boolean }` | `{ ok:true }`；只改变当前插件的菜单项运行时显隐。 |
| `window.setRegions` | `{ interactive: Rect[], hover: Rect[] }` | `{ ok:true }`；声明本窗口里哪些矩形接收点击、哪些只报告悬停。只有 `role: "edge"` 的窗口能调用，其它窗口返回错误。见下。 |
| `sidecar.status` | 无 | `{ running, state, plugin_id, pid?, port?, lastError? }`；`state` 为 `running`/`starting`/`stopped`。 |
| `sidecar.health` | 无 | 侧车 `/health` 的 JSON。 |
| `sidecar.call` | `{ endpointId, params }` | 端点响应 JSON；`endpointId` 必须在清单 `sidecar.endpoints[]` 内。 |
| `sidecar.restart` | 无 | `{ ok:true }`；停掉旧进程并重新启动，供 UI 重试。 |

`sidecar.call` 首次调用遇到 `not_running` 时，宿主会懒启动侧车并重试一次；页面仍应对 `not_running`/`refused`/`busy` 做短暂重试（首屏常并发 3 个请求）。

`window.open` 指向 `role: "edge"` 的贴边窗口时，创建和再次打开都不会抢键盘焦点，窗口固定贴在主显示器右上角，见[清单 manifest](manifest.md)。

## 贴边窗口的区域：`window.setRegions`

贴边窗口默认整窗鼠标穿透，页面上的东西一个也点不到。页面用 `window.setRegions` 告诉宿主窗口里哪些地方要接收鼠标、哪些地方只需要知道光标来没来：

```js
const invoke = window.__TAURI_INTERNALS__.invoke
await invoke('plugin_rpc', {
  token: window.__PLUGIN_TOKEN__,
  method: 'window.setRegions',
  params: {
    interactive: [{ id: 'button', x: 20, y: 30, width: 100, height: 50 }],
    hover: [{ id: 'corner', x: 240, y: 0, width: 240, height: 14 }],
  },
})

window.addEventListener('pluginhover', (event) => {
  // event.detail 形如 { id: 'corner', inside: true }
})
```

- **参数**：`Rect = { id?, x, y, width, height }`。坐标是**本窗口的逻辑像素**，原点在窗口左上角，与页面的 CSS 像素是同一个单位（可直接用 `getBoundingClientRect()`）。`x`、`y`、`width`、`height` 四个都必须是数字且不小于 0（可以是小数，也可以是 0；宽或高为 0 的矩形不包含任何点）。`id` 可以省略或写 `null`；写了就必须是不超过 128 个字符的字符串。`interactive`、`hover` 两个数组都必须给，没有就给 `[]`；每组最多 256 个矩形。
- **校验**：任何一条不满足，整次调用都返回错误、什么也不改，窗口保持上一次上报的区域。错误是一句英文说明，指出是哪一组、第几个矩形、哪个字段，例如 `interactive[0].width must not be negative`。
- **整体替换**：每次调用都换掉之前上报的全部区域；同一窗口的 `window.setRegions` 按调用顺序应用，不会让并发调用里的旧区域覆盖新区域。布局变了（展开、收起、滚动、动画走完）就再调一次。
- **只有贴边窗口能调用**：从普通窗口或 `popup` 窗口调用返回 `window.setRegions is only available to edge windows`。
- **交互区域 `interactive`**：光标落在任一矩形内时，这个窗口接收鼠标，点击、拖动、滚轮都交给页面；光标在别处时点击穿过窗口，落到下层窗口。
- **悬停区域 `hover`**：光标进出这些矩形时，宿主向页面派发 DOM 事件 `pluginhover`，`detail = { id, inside }`。`inside` 为 `true` 表示进入，`false` 表示离开；`id` 是矩形的 `id`，矩形没写 `id` 时为 `null`。从一块区域直接进入另一块时，先收到离开、再收到进入。几个矩形写同一个 `id`（包括空字符串）就算同一个区域，在它们之间移动不产生事件；没写 `id` 的矩形各自独立，在相邻匿名矩形之间移动仍会收到一次离开和一次进入（两条事件的 `id` 都是 `null`）。**悬停区域不拦截点击**：光标在里面时点击照样落到下层窗口，所以适合做「把鼠标贴到这里停一下」的热区，不会挡住下面窗口的按钮。
- **区域被换掉时**：光标正停着的区域被删掉或改小，页面收到一次 `inside: false`；新上报的区域正好盖住光标，收到一次 `inside: true`。
- **按约 30 次/秒轮询**：只要有贴边窗口上报过区域，宿主就按这个频率读全局光标位置，光标进入交互区域后最多约 33 毫秒内生效。没有贴边窗口、或都没有上报过区域时不轮询；两组都清空后，若还有悬停离开事件要派发或穿透状态要恢复，会继续轮询到这些状态收尾（左键还按住时等松开），然后停止。
- **按住鼠标左键期间不切换**：穿透状态在左键按住时保持不变。在区域里按下再拖出区域，页面照样收到后面的移动和松开；在别的窗口里拖动时经过区域，也不会被抢走。松开后的下一次轮询恢复判断。
- **作废**：窗口关闭、插件被更新或卸载后区域随之失效；再次打开的窗口从整窗穿透开始，等页面重新上报。

## 运行时菜单显隐：`menu.setVisible`

插件可以改变自己贡献给桌宠右键菜单的那一项是否显示：

```js
await invoke('plugin_rpc', {
  token: window.__PLUGIN_TOKEN__,
  method: 'menu.setVisible',
  params: { visible: true },
})
```

- `visible` 必须是布尔值；缺失或类型不对时整次调用返回错误，原显隐不变。
- 只影响**调用插件自己**的菜单项，不能指定其它插件 id。
- 状态仅保存在内存中。宿主重启、插件更新、回滚或卸载后回到清单 [`contributes.menu.hidden`](manifest.md#菜单-contributesmenu) 的默认值；插件应在窗口启动后重新上报。
- 变化后宿主通知桌宠前端刷新菜单，并按当前实际显示的插件行数重新计算菜单高度。

## 窗口激活事件：`pluginactivate`

当桌宠菜单项、设置行或插件页面的 `window.open` 指向一个**已经打开**的窗口时，宿主照常显示/激活该窗口，并向页面派发：

```js
window.addEventListener('pluginactivate', (event) => {
  // event.detail: { source: 'menu' | 'settings' | 'window.open' }
})
```

- `source: "menu"`：用户点击了桌宠右键菜单里该插件的菜单项。
- `source: "settings"`：用户点击了设置浮层里该插件的设置行。
- `source: "window.open"`：另一个插件页面调用了 `window.open`，目标窗口已经存在。
- 新建窗口不会收到这个事件；只在复用已有窗口时派发。
- 宿主其它内部打开路径（例如插件商店）不指定来源，也不派发这个事件。
- `role: "edge"` 的窗口被激活时仍然不抢键盘焦点，其余行为与普通窗口一致。

## 错误信封

传输层与端点错误统一为 JSON 字符串：

```json
{ "code": "not_running", "message": "sidecar is not running: ...", "retryable": true }
```

常见 `code`：`not_running`、`refused`、`timeout`、`transport`、`busy`、`endpoint_not_allowed`、`invalid_request`、`invalid_response`、`upstream_error`、`database_missing`、`database_busy`。

侧车返回非 2xx 时，宿主优先读取响应体里的 `{"error":"<code>"}` 并原样透出；非 JSON 响应保留原文前 300 字。前端应按 `code` 分支，不要匹配整段文案。

## 调用时序

```text
安装/打开窗口
  → 窗口先创建并显示加载态
  → 宿主按清单启动侧车（可失败）
  → 页面 model/snapshot 等首屏调用
  → sidecar.call 懒启动 + UI 重试
  → 侧车 running 后正常返回
```

侧车失败不会阻止窗口打开；错误通过 `sidecar.status.lastError` 与端点调用返回。关闭窗口时，`lifecycle=window` 的侧车在最后一个窗口关闭后停止；`lifecycle=pet` 的侧车随桌宠退出。
