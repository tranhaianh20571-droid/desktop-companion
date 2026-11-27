# P4b：旧管理页代理与只读管理窗口

> 日期：2026-11-21
> 阶段：P4b（management proxy）
> 结论：通过（只读管理壳）。待办插件 0.4.0 新增独立 `management` 窗口，插件窗口通过宿主代理加载旧群务台 `page.html` 与 `js/*`；看板、今日概览、分组和设置页在插件窗口内显示真实数据。旧页面以 `mode=plugin` 运行，未启用功能在页面侧被拦截，API 只走宿主白名单；写设置返回 403。

## 1. 范围

本阶段交付「旧管理页进插件窗口」的最小闭环：

- 新增 `management` 窗口，入口从待办看板「管理页」按钮打开；也可由测试钩子直接打开。
- 旧 `page.html`、`js/settings.js`、`icon.svg`、`manifest.webmanifest` 由 sidecar 从打包的 notice-hub 静态资源提供。
- 宿主把 `http://plugin.localhost/<pluginId>/management/...` 映射到 sidecar：
  - `index.html` → sidecar `/index.html`（注入 plugin-mode shim）
  - `js/*` → sidecar `/js/*`
  - `icon.svg`、`manifest.webmanifest` → 同名
  - `api/*` → sidecar `/api/*`（白名单）
- 旧页面使用根绝对路径 `/js/*`、`/api/*`；宿主通过页面 Referer 识别 management 窗口并代理这些子资源。
- 页面侧 shim 把 `/api/*` 重写到 `/<pluginId>/management/api/*`，并拦截未启用端点（tunnel/pair/update/calendar/sync/hosting/history/inbox/lab/onboarding 等）。
- 管理页只读：`GET /api/tasks`、`/api/overview`、`/api/meta`、`/api/settings`、平台状态、公告/通知、群状态可用；`POST /api/settings` 与任务写操作返回 403。

本阶段不做：真实平台开关/扫码/备份恢复/推送配置/模型保存、NapCat 生命周期、生产迁移。

## 2. 实现

### 2.1 宿主

- `plugin_host.rs`：
  - management 窗口 URL 特判：`http://plugin.localhost/<pluginId>/management/index.html`。
  - `management_proxy`：静态文件与 API 白名单；GET/POST 方法限制；query 透传。
  - `management_plugin_from_referer`：根绝对资源（`/js/*`、`/api/*`、`/icon.svg`、`/manifest.webmanifest`）按 Referer 归属到 management 窗口所属插件。
  - `window.open` RPC：只允许清单声明的窗口；WebView2 同步 IPC 内直接建窗会白屏，改为 120ms 后 `run_on_main_thread` 排队创建。
  - management 窗口的 initialization script 不注入 `window.__PLUGIN_TOKEN__`，只注入 `__PLUGIN_ID__`；旧页面拿不到宿主会话令牌，API 由宿主代理加 `X-Token`。
  - `forget` 返回 pluginId；新增 `has_windows_for_plugin`。窗口关闭时只有该插件最后一个窗口关闭才停 sidecar。
- `plugin_sidecar.rs`：
  - 新增 `proxy()`：GET/POST 到 sidecar，注入 `X-Token`，30s 超时，32MB 上限，返回 status/content-type/body。
  - 新增 `stop(plugin_id)`；`stop_all` 用于 pet 退出。
  - `${pluginId}` 参数替换。
- `lib.rs`：plugin 窗口销毁时按插件窗口计数停 sidecar；pet 销毁时 `stop_all`。

### 2.2 插件

- 版本 0.4.0；新增 `management` 窗口（1000×700，最小 560×400）。
- sidecar 参数新增 `--plugin-id ${pluginId}`。
- `ui/index.html` 顶部新增「管理页」按钮；点击走 `plugin_rpc.window.open`。
- sidecar 新增：
  - 静态：`/index.html`（注入 shim）、`/js/*`、`/icon.svg`、`/manifest.webmanifest`。
  - API：`/api/board`（看板归一化）、`/api/tasks`（旧页 raw board）、`/api/overview`、`/api/meta`、`/api/settings`、`/api/health`、四个平台状态、`/api/chaoxing/cookie/status`、`/api/notices`、`/api/announcements`、群状态、任务媒体。
  - 写：`POST /api/settings` 返回 403「P4b 只读管理页：保存尚未启用」；其他写路径 403 read-only。
- 页面 shim：
  - 设置 `window.__PLUGIN_MODE__`，预置 `nh_setup_wizard_seen`、`qq_digest_journey_hidden`，避免首启向导和 journey 遮罩。
  - 重写 `/api/*` 到 management 前缀。
  - 拦截未启用端点并返回安全空数据；计数写入 `window.__PLUGIN_BLOCKED__`。
  - 右下角显示「插件版 · 只读管理页」。
  - 加载后向 `/__p4b_report` 上报标题、headline、任务卡片数、stats、分组计数、blocked 数；不包含任务正文或群名。

## 3. 验证

### 3.1 管理页真实数据

`p4b-management-report.json`：

| 项目 | 值 |
|---|---|
| 页面标题 | 群务台 |
| pluginMode | true |
| headline | 2 条通知待确认 |
| 任务卡片 | 4 |
| stats | total 4、candidate 2、open 2、done 0 |
| 分组 | 待确认 2、本周 1、以后 1 |
| 被拦截端点调用 | 3 |

首屏截图 `management-final3.png`：今日概览、2 条通知待确认、0%、11 月 26 日、真实任务卡、底部待办/最近推送/收件箱/设置、右上角「插件版 · 只读管理页」。

设置页截图 `management-settings2.png`：按三处归置、常用设置（主题与外观、托管设置、推送通道、iPhone 日历、QQ 订阅群、服务自检），页面可渲染。

### 3.2 Sidecar HTTP 测试

`nh-tmp/p4b/sidecar-http/sidecar-http-test.json`：

| 检查 | 结果 |
|---|---|
| `/index.html` | 200，362,399 bytes，含 plugin shim/前缀，**不含 token** |
| `/js/settings.js` | 200，174,092 bytes，`application/javascript` |
| `/api/tasks` | 200，raw board，stats 4/2/2，分组 2/1/1 |
| `/api/board` | 200，4 条归一化任务 |
| `/api/meta` | 200，stats/readOnly |
| `/api/settings` | 200，readOnly=true |
| 四个平台状态 | 200 |
| `/api/notices`、`/api/announcements`、`/api/groups/suggest` | 200 空数据 |
| POST `/api/settings` | 403，`P4b 只读管理页：保存尚未启用` |
| POST `/api/tasks/1` | 403，`read-only phase` |
| 媒体不存在 | 404 |

### 3.3 窗口与生命周期

| 场景 | 结果 |
|---|---|
| 看板「管理页」按钮 | management 窗口打开并加载真实数据（`window.open` 排队创建） |
| management-only 启动 | 无看板时 sidecar 仍启动，管理页加载真实数据 |
| 先关 management、后关 board | sidecar 在 management 关闭后继续运行，board 关闭后优雅停止 |
| 先关 board、后关 management | sidecar 在 board 关闭后继续运行，management 关闭后优雅停止 |
| 管理页加载 | 旧页面脚本/样式/JS 均从插件代理加载，任务卡片渲染 4 条 |
| 管理页写设置 | 403，页面显示只读错误，不修改旧库 |

### 3.4 构建与测试

| 检查 | 结果 |
|---|---|
| Rust 全量测试 | 47 passed / 0 failed / 4 ignored |
| Python 编译 | `py_compile` 通过 |
| sidecar 管理页测试 | 通过 |
| 宿主集成 | 0.4.0 安装、看板、管理页、窗口生命周期通过 |
| 版本保留 | 0.1.0 / 0.2.0 / 0.3.0 / 0.4.0 |

### 3.5 包与日志卫生

- 插件 zip 120 个条目、760,634 字节；不含 `.sqlite3`、`.blob`、`.env`。
- zip 和 sidecar 日志不含真实任务标题、群名或旧 web token 值。
- 管理页 `index.html` 不含 token；token 只由宿主代理注入 `X-Token`。
- 页面 shim 不上报任务标题或群名，只上报计数和标题。

### 3.6 制品哈希

| 制品 | SHA-256 |
|---|---|
| `todo-real-0.4.0.zip` | `ab075fa83383236ca55143bcbf5d2161db76b6fbf796b1f1c0f484edde8eaa32` |
| `plugin.json` | `4a677623e3536418dd0c826992e7191afdbcfd44a4d47e610ae88792f83c4f81` |
| `noticehub_sidecar.py` | `43be5b663fe903be362bf3b271d2415f64439cdd92d8a56b71019f2b4463fd1d` |
| `ui/index.html` | `25894bb86c94893239d38a8c3dded3db4bdd36b3c5d5b0ed7100f2c0000a7432` |
| `ui/todo.js` | `0b0c98935b72f6359abbd6aa1b763f14bb21dd0ddcf59e57147353ac494f6c6e` |
| `p4b-management-report.json` | `eecb0841f9183e9e4d17b3479767b01735c6eb3f9ba48cd2434434ddaf17011b` |
| `sidecar-http-test.json` | `e982e4395a4254e9f0cbe567d4af9ca589ec3da012f84c619ba3c650e0e45dfd` |
| `management-final3.png` | `8050e0cb01178a877849f91ff53813ff07cdcb1be61646f657b286032ea843af` |
| `management-settings2.png` | `911e9ef7d7beeb1549363425270b5aaec7339fc855565a49ff9b671e97505158` |

## 4. 限制与未做

- P4b 是**只读管理壳**：设置保存、平台开关、扫码、群白名单、备份恢复、推送/模型配置仍未启用；点击会显示 403/只读错误。
- 未实现 NapCat 生命周期、学习通 Cookie 写入、备份恢复、公告操作、公网/配对/更新/日历/收件箱/历史/实验室等；页面 shim 把这些端点拦截为空响应，不发网络请求。
- 旧页面仍可能显示部分默认值或只读错误；管理页不是重写后的 v1 设置页。
- sidecar 仍是 notice-hub 的只读切片，不是完整服务；`runtime/noticehub` 是构建时源码快照，正式发布需 PyInstaller。
- 未做插件菜单/商店 UI；管理页入口目前是看板按钮和测试钩子。
- 生产 exe 未替换。

## 5. 下一步

1. **插件菜单/商店 UI**：右键菜单列出已安装插件、安装/卸载/打开、未验证标记；替换 `PET_PLUGIN_TODO*` 测试钩子。
2. **管理页写能力**：按 v1 白名单逐步开放平台开关、群白名单、扫码、Cookie、备份恢复、推送/模型配置；宿主代理与 sidecar 同步加端点。
3. **sidecar 运行化**：自动退避重启、DPAPI 按插件密钥、NapCat 附着/自启、8765/8766 冲突。
4. **真实迁移 gate**：在用户确认后停旧服务、恢复自启动/看门狗、切换生产数据目录；失败回滚到旧快照。
