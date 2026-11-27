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
| `window.open` | `{ windowId }` | `{ ok:true, queued:true, windowId }`；窗口在 IPC 返回后创建。窗口必须已在清单声明。 |
| `window.close` | 无 | `{ ok:true }`；关闭当前窗口。 |
| `sidecar.status` | 无 | `{ running, state, plugin_id, pid?, port?, lastError? }`；`state` 为 `running`/`starting`/`stopped`。 |
| `sidecar.health` | 无 | 侧车 `/health` 的 JSON。 |
| `sidecar.call` | `{ endpointId, params }` | 端点响应 JSON；`endpointId` 必须在清单 `sidecar.endpoints[]` 内。 |
| `sidecar.restart` | 无 | `{ ok:true }`；停掉旧进程并重新启动，供 UI 重试。 |

`sidecar.call` 首次调用遇到 `not_running` 时，宿主会懒启动侧车并重试一次；页面仍应对 `not_running`/`refused`/`busy` 做短暂重试（首屏常并发 3 个请求）。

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
