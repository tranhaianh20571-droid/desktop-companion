# 桌宠插件化与官方插件商店

> 决策记录，字段与行为以 [`docs/plugins/`](../plugins/README.md) 和源码为准。2026-11-27 起复盘已从宿主删除，改为 `official/` 里的签名插件；本文中“v1.1 宿主内复盘”等表述均为历史决策。

* **Author:** tranhaianh20571-droid
* **Status:** Draft
* **Date:** 2026-11-20

--------------------------------------------------------------------------------

## V1 Scope Decision (2026-11-20)

用户确认 v1 只交付“宿主内核 + 待办插件 + 本地 zip 安装 + 迁移”。本决定覆盖下文冲突处：

- v1 官方商店只列待办；AI 复盘放到 v1.1。现有内置复盘在 v1.1 迁移前保留为过渡功能，不上架、不改命令；v1.1 插件上线后再删除内置入口。
- 管理页不重写成十个 React 页面；v1 在插件窗口内加载保留的旧管理页，看板保持 React；后续逐页替换。
- 分发只支持本地 zip/tarball 和内置官方目录；不做 GitHub 链接解析、Ed25519 签名、撤销、key 轮换、自动更新。
- 插件 UI 默认独立 webview + 单条 `plugin_rpc`；iframe 只作为后续 spike，不阻塞 v1。
- 安装器用 staging + `current.json` + 保留上一版；不做 journal、宿主数据快照、多版本降级。数据备份由插件负责。
- 待办 sidecar 只用 HTTP 内部 API；不做 stdio 控制通道。复盘 sidecar 在 v1.1 再引入。
- UI 隔离；sidecar 拥有当前用户权限，不能承诺“读不到别的插件数据”。
- 设计评审的阻断项见 `review/consolidated_review_report.md`；实现前必须先修 B1–B9。

## Terms

| 术语 | 本文含义 |
|---|---|
| 群务台 / notice-hub / noticehub | 现在独立的 Python 待办服务及其安装目录。旧插件 id `noticehub` 只作为迁移别名，新 id 用反向域名。 |
| 桌宠 / 宿主 | Tauri + React 的桌面应用；只负责窗口、安装、RPC、sidecar 和密钥。 |
| 插件 | 清单 + 预构建 UI + 可选 sidecar 的包；可安装、启用、禁用、卸载。 |
| sidecar | 插件携带的本机后台程序；以当前用户权限运行，宿主无法沙箱。 |
| ZCode | 本机会话数据库；复盘插件只读访问。 |
| NapCat / OneBot | QQ 接入框架和协议；QQ 桌面端可以不开，但 NapCat 登录进程必须运行。 |
| DPAPI | Windows 用户级密钥保护；防离线窃取，不防同用户进程。 |
| RPC | 插件 UI 到宿主的版本化调用通道；会话令牌绑定 pluginId。 |
| 版本回退 | 插件升级失败时切回上一版代码；不改变数据。 |
| 迁移回滚 | 待办迁移失败时恢复旧群务台快照；会放弃切换后的新数据。 |

## Overview

桌宠从“内置待办与复盘的应用”改成“只负责宿主能力的插件平台”。v1 先交付待办插件：它可独立安装、升级、卸载，安装后才在右键菜单和设置页出现。官方商店 v1 只列待办；第三方插件不上架，用户自行下载 zip/tarball 安装，标记为未验证、不自动更新。

待办插件取代现在独立的群务台网页和托盘，携带采集器 sidecar、看板和管理页；首次安装时把本机现有群务台数据复制迁移到插件数据目录，旧安装冻结保留用于回滚。v1 的管理页先加载保留的旧页面，看板保持 React；AI 复盘插件放到 v1.1。插件 UI 与宿主隔离，插件不能直接调用 Tauri 命令。

## The Problem

现在有三件事被绑在一起：

1. **待办只是群务台网页的客户端**。采集、模型提取、配置、日志、备份和扫码登录都在一个独立 Python 服务里，网页是唯一的管理面。桌宠的待办插件只调用 `/api/tasks`，无法独立安装、升级或卸载；用户要同时维护两个程序和两个入口。
2. **AI 复盘写死在桌宠里**。它通过宿主注册的 Tauri 命令直接读 ZCode 数据库，使用宿主自己的模型配置和窗口。它不能单独更新，也无法在卸载后彻底移除。
3. **现有插件系统没有边界**。插件是编译期静态导入的 React 组件，直接渲染在桌宠 webview 里；`getSetting` 接受调用方传入的任意插件 ID；一个坏插件会让整个菜单白屏；`open_panel` 创建的窗口没有路由。任何“下载插件”的方案如果沿用这个结构，下载的代码就能调用全部 Tauri 命令。

用户要的是：待办先像普通插件一样安装，安装后才出现入口；第三方可以按公开契约开发插件，自己下载 zip 安装；群务台不再有网页，但现有的待办、白名单、扫码、备份、日志等能力不能丢；现有本机数据要迁移过去，旧安装还能回滚。AI 复盘在 v1.1 按同一契约迁移。

这件事的难点不在界面，而在边界：插件 UI 如何与宿主隔离、后台组件以什么权限运行、旧数据如何一次性迁移、商店如何在不自建服务器的情况下分发和建立信任。任何一项没有定清楚，后面的安装器和商店都建在沙子上。

## Goals

1. **插件宿主，不新增内置业务**：桌宠不新增内置待办或复盘；待办以插件提供。现有内置复盘在 v1.1 迁移前保留为过渡功能，v1.1 插件上线后删除。未安装待办插件时，右键菜单和设置页没有待办入口。
2. **v1 只交付待办插件**：待办有清单、版本、设置、数据目录和 sidecar，可独立安装、升级、卸载；AI 复盘放到 v1.1，不在 v1 商店出现。
3. **官方商店只列待办**：目录是内置静态文件；应用内置一份，联网时可选刷新；离线可浏览目录，安装需要本地包或已下载的包。第三方插件不上架，用户自行下载 zip/tarball 安装，标记未验证、默认关闭、不自动更新。
4. **管理能力不丢**：v1 待办插件保留看板、平台开关与群白名单、NapCat 扫码/状态/诊断、学习通 Cookie、备份/恢复、插件更新、防火墙/网络诊断、日志/重启、模型配置/推送通道/公告；管理页在插件窗口内加载旧页面，不重写成 React。
5. **迁移不丢数据**：首次安装待办插件时，现有待办、设置、白名单、媒体和模型配置迁移到插件数据目录；迁移后任务计数、最大 ID、媒体数量与源库一致；旧安装冻结，失败可回滚；回滚前提供手动导出，回滚不合并切换后的新数据。
6. **插件 UI 隔离**：插件 UI 运行在独立 webview 中，只能通过宿主绑定 pluginId 的版本化 RPC 调用能力；恶意 fixture 插件无法调用 Tauri 命令、读取宿主 DOM 或其他插件 UI；一个插件崩溃或清单损坏不影响桌宠和其他插件。
7. **sidecar 可控**：待办 sidecar 随桌宠启动和退出；宿主负责健康检查、退避重启、优雅退出、进程树终止和日志；连续启停 10 次后不留下孤儿进程；端口冲突和启动失败有可操作提示。
8. **模型配置独立、密钥不落地**：每个插件有自己的 endpoint、模型和密钥条目；密钥由宿主按插件 ID 用 DPAPI 保管，插件 UI 和日志看不到明文，sidecar 通过 stdin 在启动时接收。
9. **可验证的交付**：每个阶段有明确的测试证据；安装、更新、回滚、卸载、迁移失败、恶意插件、端口冲突和磁盘不足都有对应测试或演练。

## Non-Goals

* 钉钉/微信/QQ 客户端关闭时仍持续生成待办。客户端保持打开；持续监听依赖它们。
* 群务台继续提供网页或托盘。
* v1 删除现有内置复盘；它在 v1.1 插件上线后删除。
* AI 复盘插件进入 v1；它在 v1.1 交付。
* 把旧管理面重写成十个 React 页面；v1 先嵌入保留的旧页面。
* GitHub 仓库/Release 链接解析；v1 只支持本地 zip/tarball 和内置官方目录。
* 商店 Ed25519 签名、撤销列表、key 轮换、自动更新；v1 只做内置目录 + 包 SHA-256，不做目录签名。
* 沙箱 iframe 作为主路径；v1 默认独立 webview。
* 安装器 journal、宿主数据快照、多版本降级；v1 用 staging + current 指针 + 保留上一版。
* 自建云服务器、账号体系、遥测、评分、搜索、插件依赖解析、应用内商店后台。
* 第三方 sidecar 进入官方商店；插件间 RPC、共享模型服务、双写或迁移后的数据合并。
* Windows 以外的平台；日历订阅、iPhone 配对、局域网/公网地址、手机端访问。

## Open Questions and Known Blockers

* **B1 RPC 数据通道**：v1 必须有 `sidecar.call(endpointId, params)`、端点白名单和会话令牌；当前文档的方法表不够，实现前必须补。
* **B2 迁移执行者与顺序**：必须定义一条状态机和 `legacy_restore`，负责停旧 launcher、禁用自启动/看门狗、验 PID/端口、备份、切换和回滚；不得先启新 sidecar 再迁移。
* **B3 窗口 label/协议/capability**：Tauri label 不能含点号；Windows 自定义协议是 `http://plugin.localhost`；插件窗口需要单独 capability 文件，只允许 `plugin_rpc`。
* **B4 打包链路**：Vite 多入口输出、共享 chunk、PyInstaller one-file/one-folder、`main.py` 子命令和 sidecar 路径必须对齐。
* **B5 管理端点清单**：列出 v1 允许的旧 API 端点（入参/出参/UI/测试），拒绝 tunnel/pair/update/napcat-install 等非 v1 路由。
* **B6 测试基线**：`test_routes.py` 的路由计数、前端测试数量、Rust 45 项基线都要更新；命令用退出码，不写死数字。
* **P0-1 隔离 spike**：独立 webview + `plugin_rpc` 的 capability、导航守卫和消息来源校验需要实测。
* **P0-2 sidecar 生命周期**：作业对象、优雅退出、进程树终止、端口冲突、崩溃循环和孤儿清理需要用 stub sidecar 做故障注入。
* **P0-3 旧库备份**：两个 SQLite、WAL、媒体索引和 blob 的停止/备份/校验流程需要在真实数据副本上 dry-run。

## Critical User Journeys

### CUJ 1: 从官方商店安装待办并迁移旧数据

* **Given**：桌宠已安装，尚未安装待办插件；本机存在旧群务台安装和真实数据。
* **When**：用户右键桌宠 → 插件商店 → 安装「待办」；阅读权限页和迁移说明；确认迁移。
* **Then**：插件安装到独立版本目录，先不启动 sidecar；迁移向导显示源目录、待办数、媒体数、磁盘需求；旧服务停止；两个 SQLite、媒体和配置复制并校验；原子切换后才启动 sidecar；看板出现，计数与旧库一致；旧安装保留但冻结；设置页显示“可回滚”和导出入口，并提示是否随 Windows 启动桌宠；未开启时看板显示“采集已停止”。

### CUJ 2: 日常查看和处理待办

* **Given**：待办插件已安装，桌宠运行，钉钉/微信/QQ 客户端按用户习惯保持打开。
* **When**：用户右键桌宠 → 「待办」；查看待处理、待确认、已完成；完成或删除一条待办。
* **Then**：面板在 1 秒内显示缓存或加载状态；操作写回 sidecar；失败时保留原状态并显示可操作错误；不打开浏览器，不出现旧群务台网页。

### CUJ 3: 管理消息源、扫码、备份和日志

* **Given**：待办插件已安装并运行。
* **When**：用户进入待办设置，切换平台、编辑群白名单、打开 NapCat 扫码、更新学习通 Cookie、执行备份、查看日志或重启 sidecar。
* **Then**：每项操作有明确结果；扫码二维码在插件面板内显示；备份产物路径可见；日志可打开；重启后看板恢复，任务不丢；防火墙/网络页显示“仅本机回环”的诊断结果，不再提供局域网/公网入口。

### CUJ 4: 安装未验证的第三方插件

* **Given**：用户在设置中打开“允许安装未收录插件”的高级开关。
* **When**：用户选择本地 zip/tarball。
* **Then**：宿主校验清单、路径、兼容和 SHA-256；显示插件名、版本、发布者、权限、是否含本机程序、文件哈希和红色“未验证”；用户显式确认后安装；菜单出现；插件不自动更新；详情页记录来源和哈希。GitHub 链接安装在 v1.1 再提供。

### CUJ 5: 安装并使用 AI 协作复盘（v1.1）

* **Given**：桌宠运行，AI 复盘插件已安装，ZCode 会话库存在。
* **When**：用户右键 → 「AI 协作复盘」；首次配置模型；打开概览或习惯诊断；发送一次预览后的 AI 请求。
* **Then**：独立窗口打开；sidecar 随桌宠启动，窗口直接可用；只读读取 ZCode 库；模型配置属于该插件；密钥不出现在 UI/日志；数据库缺失、忙或不兼容时显示可操作错误；发送前可预览和删减内容。

### CUJ 6: 迁移失败或回滚

* **Given**：待办插件安装或迁移过程中，旧服务无法停止、磁盘不足、源库损坏，或新 sidecar 启动失败。
* **When**：用户看到失败提示并选择重试、取消或回滚。
* **Then**：失败发生在切换前时，旧服务保持原状，“取消”只清理 staging；切换后失败时，停新 sidecar、恢复旧自启动、重启旧服务；回滚前提示导出新数据；回滚恢复旧快照，不合并切换后的新数据；任何情况下不删除旧安装和日志。

### CUJ 7: 卸载插件

* **Given**：插件已安装并有数据。
* **When**：用户在设置中卸载。
* **Then**：sidecar 停止；菜单和设置入口消失；默认保留插件数据和密钥，提示可重装；用户可勾选“同时删除数据”；若待办插件有迁移标记，额外提供“恢复旧群务台并重新启用自启动”。

## Technical Plan (Architecture)

### 1. 分层与职责

```text
┌────────────────────────────────────────────────────────────┐
│ 桌宠宿主（Rust/Tauri）                                      │
│ 窗口/托盘/菜单  插件管理器  安装器  独立 webview 宿主        │
│ RPC 代理   sidecar 监督   按插件密钥库   内置商店目录          │
└───────────────┬──────────────────────────────┬─────────────┘
                │ 版本化 RPC，宿主绑定 pluginId │ 进程监督
┌───────────────▼──────────────┐   ┌───────────▼─────────────┐
│ 插件 UI（独立 webview）       │   │ 插件 sidecar            │
│ 待办看板/管理页               │   │ 采集、模型调用          │
└──────────────────────────────┘   └─────────────────────────┘
```

宿主负责：窗口与托盘、右键菜单生成、插件安装/更新/卸载、包校验、独立 webview 宿主、RPC 路由与会话令牌、sidecar 启停与健康检查、按插件命名空间的 DPAPI 密钥库、日志与状态页、内置商店目录。

宿主不负责：待办/复盘业务、选择模型、prompt、插件数据 schema、解析插件数据内容、运行构建脚本。插件专属的 Tauri 命令（`noticehub_request`、`coach_*`、`ai_*`、`templates_*`、`open_coach_window` 等）在 v1.1 复盘插件上线后删除或泛化为通用 RPC；v1 保留内置复盘过渡命令。宿主只允许对插件数据目录做不解析内容的复制/改名，用于安装失败回退。

插件包由清单、预构建 UI 和可选 sidecar 组成；包内不得有用户数据、密钥、构建脚本、`node_modules`、`.venv` 或绝对路径。

### 2. 插件清单

```json
{
  "schemaVersion": 1,
  "id": "com.desktopcompanion.todo",
  "name": "待办",
  "version": "1.0.0",
  "description": "把群务台待办和消息源管理放进桌宠",
  "author": { "name": "Desktop Companion", "url": "https://github.com/..." },
  "license": "MIT",
  "engines": { "pet": ">=0.2.0, <0.3.0", "api": 1 },
  "entry": { "ui": "ui/index.html" },
  "contributes": {
    "menu": { "label": "待办", "icon": "ui/icon.png", "order": 10 },
    "windows": [
      { "id": "board", "title": "待办", "width": 900, "height": 640 },
      { "id": "management", "title": "待办管理", "width": 920, "height": 700 }
    ]
  },
  "permissions": {
    "storage": true,
    "secrets": true,
    "notifications": true,
    "openExternal": true,
    "network": ["127.0.0.1"],
    "sidecar": true
  },
  "settings": [
    { "key": "model.endpoint", "type": "string", "label": "模型地址" },
    { "key": "model.apiKey", "type": "secret", "label": "模型密钥" },
    { "key": "model.name", "type": "string", "label": "模型名称" },
    { "key": "refreshMs", "type": "number", "label": "刷新间隔", "default": 5000 }
  ],
  "sidecar": {
    "command": "bin/noticehub-sidecar/noticehub-sidecar.exe",
    "args": ["sidecar", "--data-dir", "${dataDir}", "--log-dir", "${logDir}", "--port", "8766", "--token-stdin", "--api-only"],
    "port": 8766,
    "endpoints": [
      { "id": "tasks.list", "method": "GET", "path": "/api/tasks", "timeoutMs": 10000 },
      { "id": "tasks.action", "method": "POST", "path": "/api/tasks/:id", "timeoutMs": 10000 },
      { "id": "settings.get", "method": "GET", "path": "/api/settings", "timeoutMs": 10000 },
      { "id": "health", "method": "GET", "path": "/api/health", "timeoutMs": 3000 }
    ],
    "health": { "type": "http", "path": "/api/health", "intervalMs": 10000, "timeoutMs": 3000, "failures": 3 },
    "shutdown": { "type": "graceful", "graceMs": 5000 },
    "restart": { "maxAttempts": 5, "backoffMs": 1000, "backoffFactor": 2 },
    "singleton": true
  },
  "data": { "version": 1 }
}
```

约束：

- `id` 使用反向域名；官方使用 `com.desktopcompanion.*`，手动安装禁止占用该前缀；旧 `noticehub` 作为别名迁移。
- `entry.ui` 只能是包内相对路径；禁止 `..`、绝对路径和符号链接。UI 是预构建 HTML，不是宿主导入的 React 组件。
- 版本轴分开：`schemaVersion`（清单）、`engines.api`（RPC）、`engines.pet`（宿主）、`data.version`（插件数据）。不兼容时禁用插件并保留数据。
- `sidecar.endpoints` 是 `sidecar.call` 的白名单：每项含 id、method、path、timeoutMs、maxBytes；宿主只按 id 路由到 sidecar，不接受任意路径或 URL。清单可引用目录中的共享端点定义，构建时合并校验；插件不能在运行时自报端点。完整列表见 §7。
- v1 官方插件自带管理页；清单里的 `settings` schema 主要留给 v1.1 的宿主表单，v1 不渲染通用设置表单，宿主只保管密钥。
- `permissions` 对 UI-only 插件由宿主强制执行；对 sidecar 只作披露，因为 Windows 无法限制同权限进程。`permissions.network` 对 UI-only 插件按域名执行；sidecar 的模型请求不受宿主强制限制，安装页必须把“可访问网络”作为权限展示。
- sidecar 的端口和访问令牌由宿主分配并注入，不作为用户设置暴露；用户只配置模型、刷新间隔等业务选项。
- `settings` 的 `secret` 字段进入宿主密钥库；UI 只读到 `hasKey`，不读明文。

### 3. UI 隔离与 RPC

- v1 默认使用独立 webview：每个插件窗口 label 为 `plugin-<hash>-<windowId>`（id 先编码，避免点号和长度问题），由宿主创建，窗口能力只允许 `plugin_rpc` 与基础窗口操作；不使用同 webview 渲染。
- 插件窗口加载 `http://plugin.localhost/<编码id>/<windowId>/ui/index.html`；窗口 id `management` 例外，映射到 sidecar 的 `/management/index.html`（页面本身是 sidecar 的 `/index.html`）。宿主协议处理器只服务该插件目录或 management 代理，并把白名单 `/api/*` 代理到 sidecar，token 由宿主注入。React 看板用 `sidecar.call`，旧管理页用相对 `/api/*`，两条路径共用同一端点白名单。
- 导航守卫禁止插件窗口跳转到外部 URL；新窗口、下载和外链统一交宿主确认。插件不能覆盖宿主外框。
- 插件 UI 不能直接调用 Tauri 命令。宿主为每次窗口打开签发会话令牌，RPC 请求必须携带令牌；宿主按令牌绑定 pluginId，不接受插件自报 ID。
- RPC 方法：`settings.get`、`settings.set`、`secret.has`、`secret.set`、`notify`、`window.open`、`window.close`、`sidecar.status`、`sidecar.restart`、`plugin.log`，以及 `sidecar.call(endpointId, params)`。`sidecar.call` 只转发到调用者自己的 sidecar，按清单声明的端点白名单执行，JSON 限制 1 MB 和 10 秒，拒绝任意路径或任意 URL。媒体和二维码不走 JSON，走宿主代理的二进制通道，单独限制大小和 content-type。
- 待办看板和管理页都在插件窗口内；看板用现有 React，管理页加载 sidecar 保留的旧页面。窗口标题、图标、最小尺寸来自清单，插件不能覆盖宿主外框。
- 沙箱 iframe 只作为后续 spike，不进入 v1 主路径；如果未来启用，它必须复用同一 RPC 契约和会话令牌。

**Tauri 命令 ACL 与协议注册（实现约束）**

- 只改 `capabilities/*.json` 不能限制 `generate_handler!` 注册的 app 命令。`build.rs` 必须用 `tauri_build::try_build` + `AppManifest::new().commands(&[...])` 生成命令权限；`permissions/app.toml` 声明 `allow-plugin-rpc` 和现有命令的 allow 项。
- `capabilities/default.json` 为 pet/panel/coach/settings 显式列出所需命令；`capabilities/plugins.json` 只列 `allow-plugin-rpc` 和窗口基础权限。启用 AppManifest 后所有 app 命令默认拒绝，必须逐项列出；P0 用恶意 fixture 验证 `quit_app`、`noticehub_request` 等被拒。
- 自定义协议不能在 `tauri.conf.json` 注册；在 `lib.rs` 用 `Builder::register_uri_scheme_protocol("plugin", ...)` 注册。Windows 上 URL 为 `http://plugin.localhost/...`；协议处理器只服务该插件目录和 management 代理。
- 过渡期保留的内置复盘命令也必须列入 `default.json` 的 allow，不能靠“窗口标签检查”作为唯一防线。

### 4. sidecar 监督

- v1 只有待办 sidecar，使用 HTTP 内部 API；复盘 sidecar 在 v1.1 引入。宿主以子进程启动 sidecar，参数按 argv 数组传递，不经过 shell；`dataDir`、`logDir`、端口由宿主按清单固定；访问令牌通过 stdin 下发，不放 argv。
- 待办沿用 8765（OneBot）和 8766（web/API）；启动前检测端口占用，旧服务仍在运行时阻止启动并提示先退出旧群务台，不做静默抢占。只绑定 127.0.0.1，强制非空 token。
- Windows 作业对象设置 `KILL_ON_JOB_CLOSE`；退出时先请求 sidecar 优雅停止，宽限期后终止进程树；健康检查失败按 1/2/5/10 秒退避重启，最多 5 次，超过后停止并在插件状态页显示日志入口。
- 日志由宿主捕获 stderr/文件，stdout 不承载协议；密钥和 token 在写入前脱敏。待办 sidecar 随桌宠启动和退出；关闭窗口等于收进托盘，退出桌宠等于停止采集，界面必须写清。迁移完成时提示是否随 Windows 启动桌宠；未开启时看板显示“采集已停止”。

### 5. 插件管理器与安装器

包布局：

```text
todo-1.0.0.zip
  plugin.json
  ui/index.html
  ui/assets/...
  bin/noticehub-sidecar/...
  LICENSE
  README.md
```

安装流程（v1 只支持本地 zip/tarball 和内置官方目录）：

1. 从本地文件或内置目录取得包，复制到同卷临时目录。
2. 校验包 SHA-256、zip 条目（无绝对路径、无 `..`、无符号链接）、文件数和解压大小上限；v1 不做目录签名或撤销。
3. 解压到 staging；校验清单、入口、sidecar 路径、宿主/API 兼容、磁盘空间。
4. 展示权限页；含 sidecar 时额外展示“本机程序，桌宠无法沙箱限制”。用户确认。
5. 如果已安装旧版本，停 sidecar；原子切换到 `versions/<version>`，更新 `current.json`，保留上一版；数据备份由插件负责，宿主不做数据快照。
6. 启动 sidecar，健康检查；成功则通知完成；失败则切回上一版并保留日志。

待办首次安装若检测到旧群务台数据，安装完成后不直接启动 sidecar，先进入迁移向导；迁移完成并校验通过后再首次启动。其他插件按上面的流程直接启动。

更新与降级使用同一流程；不做 journal、多版本降级或宿主快照。卸载时停 sidecar，删除版本目录和 `current.json`，默认保留数据和密钥；用户可勾选删除数据。所有安装操作加全局锁，同一时间只允许一个。

**数据目录布局**

```text
plugins/<id>/
  current.json                 # 当前版本、来源、SHA-256、安装时间
  versions/<version>/          # 代码与 UI；保留上一版
  data/                        # 插件自己的数据；宿主不解析
  logs/                        # sidecar 日志，宿主轮转
```

宿主只允许对 `data/` 做不解析内容的复制/改名，用于安装失败回退；schema、备份和迁移由插件负责。

**回退语义**

| 场景 | 触发 | 动作 | 数据结果 |
|---|---|---|---|
| 版本回退 | 插件升级或启动失败 | 切回上一版 `versions`，保留新版本目录 | 数据不改；插件必须兼容旧 `data.version`，不兼容则拒绝回退并提示导出 |
| 迁移回滚 | 迁移中或切换后失败 | 停新 sidecar；恢复旧快照和旧自启动；重启旧服务 | 切换后的新数据不合并；回滚前导出 |
| 卸载 | 用户卸载 | 停 sidecar；删除代码和 `current.json` | 默认保留数据和密钥；可勾选删除 |
| 禁用 | 用户禁用或版本不兼容 | 停 sidecar；隐藏菜单 | 数据保留 |

### 6. 官方商店与手动安装

v1 商店只列待办一个官方插件。目录是随应用发布的内置静态 JSON，包含 id、版本、宿主范围、API 版本、下载地址、SHA-256、大小、权限和是否含本机程序；安装时校验包 SHA-256。官方待办包放在固定 GitHub Release 资产，目录写死 URL 和哈希，安装时直接下载，不调用 GitHub API 解析资产；离线时用本地 zip。v1 不做目录签名、Ed25519、keyId 轮换、last-known-good、撤销列表或启动联网检查。

官方目录中的插件由维护者构建和检查；UI 写“官方收录不等于安全审计”。第三方插件不上架，用户在设置的高级开关后用本地 zip/tarball 安装；安装页显示发布者、文件哈希、红色“未验证”、是否含本机程序；不自动更新，记录来源和哈希，禁止占用 `com.desktopcompanion.*`。v1 不做 GitHub 仓库/Release 链接解析。

### 7. 待办插件

**运行形态**：sidecar 是现有 notice-hub Python 服务的打包版本，使用 `sidecar` 子命令启动，只绑定 127.0.0.1，保留现有 `/api/*` 管理接口；`--api-only` 只表示不自动打开浏览器、不启动托盘，不关闭 management 页面。不再提供网页入口和托盘。插件 UI 通过宿主 `sidecar.call` 调用白名单端点，token 由宿主注入，UI 永远看不到明文。

**管理面**：v1 不重写十个 React 页面。看板使用现有 React；平台开关、群白名单、NapCat 扫码/诊断、学习通 Cookie、备份/恢复、插件更新、防火墙诊断、日志/重启、模型/推送/公告等管理页，在插件窗口内加载 sidecar 保留的旧管理页面，隐藏已砍功能。宿主代理只转发 v1 端点白名单；tunnel、pair、旧 update、napcat install/autosetup/launch 等路由在 sidecar 中关闭并返回 404。

| 功能 | v1 处理方式 |
|---|---|
| 看板、待办操作 | 复用 `/api/tasks`、`/api/tasks/<id>` 和媒体接口 |
| 平台开关、群白名单 | 加载旧管理页；代理只允许对应读写端点 |
| NapCat 扫码、状态、诊断 | 加载旧管理页；只保留扫码/状态/诊断，安装和重启后置 |
| 学习通 Cookie | 加载旧管理页；只显示是否已配置，不回显完整 Cookie |
| 备份/恢复 | 加载旧管理页；恢复前停 sidecar，完成后重启 |
| 插件更新 | 设置页显示插件版本，调用宿主本地包更新；旧程序更新器移除 |
| 防火墙/网络 | 仅回环诊断；不提供局域网/公网入口，不暴露 firewall/allow |
| 日志/重启 | 宿主捕获 sidecar 日志；插件页提供打开日志和重启 |
| 模型配置/推送/公告 | 加载旧管理页；模型密钥进宿主密钥库 |

**v1 端点白名单**（宿主代理和 `sidecar.call` 共用；其他路径返回 404）：

| 方法 | 路径 | 用途 |
|---|---|---|
| GET | `/api/tasks`、`/api/tasks/<id>/media/<hash>`、`/api/overview`、`/api/meta`、`/api/health` | 看板、媒体、概览、设置元数据、健康 |
| GET | `/api/groups/suggest`、`/api/qq/groups/status` | 群白名单建议与 QQ 群状态 |
| POST | `/api/tasks/<id>`、`/api/tasks/<id>/delete-source`、`/api/tasks/pin`、`/api/tasks/urgent`、`/api/tasks/create`、`/api/tasks/clear-finished` | 待办操作 |
| GET/POST | `/api/settings`；POST `/api/settings/test-llm`、`/api/settings/test-push` | 设置、模型/推送测试 |
| GET | `/api/dingtalk/status`、`/api/dingtalk/groups`；POST `/api/dingtalk/scan` | 钉钉状态与扫码 |
| GET | `/api/wechat/status`、`/api/wechat/groups`；POST `/api/wechat/scan` | 微信状态与扫码 |
| GET | `/api/napcat/status`、`/api/napcat/doctor`、`/api/napcat/groups`、`/api/napcat/qrcode`；POST `/api/napcat/connect` | QQ/NapCat 扫码、状态、诊断 |
| GET | `/api/chaoxing/status`、`/api/chaoxing/courses`、`/api/chaoxing/cookie/status`；POST `/api/chaoxing/cookie/validate`、`/api/chaoxing/auto_cookie` | 学习通 Cookie |
| GET | `/api/backup` | 备份；恢复由宿主侧 helper 完成 |
| GET | `/api/firewall/status` | 回环诊断 |
| GET | `/api/notices`、`/api/announcements` | 公告/通知只读 |

拒绝的端点（v1 关闭并返回 404）：`/api/tunnel/*`、`/api/pair/*`、`/api/update/*`、`/api/napcat/install|autosetup|launch|restart`、`/api/firewall/allow`、`/calendar*`、`/setup`、`/api/onboarding/*`、`/api/hosting/*`、`/api/history/*`、`/api/inbox/*`、`/api/lab/*`、`/api/community/*`、`/api/sync/*`、`/api/donate/*`、`/api/app/*`、`/api/session/exchange`、`/api/subscriptions`、`/api/config/audit`、`/api/selfcheck`、`/api/ping`。

旧管理页以 `mode=plugin` 加载，页面脚本在该模式下隐藏已砍标签并跳过对应请求；验收时记录网络调用，非白名单请求必须为 0。管理页在独立的插件窗口中打开；宿主把 `/management/*` 映射到 sidecar：

| 宿主路径 | sidecar 路径 |
|---|---|
| `/management/index.html` | `/index.html` |
| `/management/js/*` | `/js/*` |
| `/management/icon.svg` | `/icon.svg` |
| `/management/manifest.webmanifest` | `/manifest.webmanifest` |
| `/management/api/*` | `/api/*`（白名单 + token 注入） |
| 其他 `/management/*` | 404 |

`page.html` 在 plugin 模式下不加载 `pair.js`，并跳过 selfcheck、tunnel、pair、calendar、update 的初始化请求；`settings.js` 需要 `/api/meta`。token 不出现在 URL 或页面脚本中。

**迁移状态机（v1）**

| 状态 | 执行者 | 动作 | 失败处理 |
|---|---|---|---|
| detect | 待办 sidecar | 找旧安装和 `.env`，解析 `QQ_DIGEST_DATA_DIR`/`NOTICEHUB_DATA_DIR`/`NOTICEHUB_ENV` | 没有旧数据则跳过迁移，空库启动 |
| preflight | sidecar + 宿主 UI | 校验两个库、WAL、媒体、磁盘、端口、旧进程 | 中止，旧服务不动 |
| stop_old | 宿主 UI + 旧 launcher | 用现有退出机制（托盘退出/`--quit`）请求旧 launcher 退出；禁用计划任务/自启动/看门狗并记录原状态；确认 PID 消失、8766 空闲 | 需要提权时先提示；用户取消则中止；不强杀 |
| snapshot | sidecar | SQLite backup API 导出两个库；复制媒体、配置；校验计数/哈希 | 清理 staging，重启旧服务 |
| stage | sidecar | 写入 `data.new`；写 `migration.json` 草稿 | 清理，重启旧服务 |
| cutover | 宿主 | 原子 rename；切换 current 指针；冻结旧安装 | 恢复旧自启动，保留旧数据 |
| start_new | 宿主 | 启动新 sidecar；健康检查 | 停新、恢复旧自启动、重启旧 |
| verify | sidecar + 宿主 | 任务数、最大 ID、blob 数、媒体抽检 | 回滚并保留新数据供诊断 |
| done | 宿主 | 写迁移标记；提示可回滚和导出 | — |

迁移执行者：待办 sidecar 的 `migration` 模块；宿主只提供目录选择、进度、停止/启动和回滚编排，不提供通用杀进程 API。宿主侧 `legacy_restore` 模块负责恢复旧自启动并重启旧服务，不依赖新 sidecar；禁用计划任务/看门狗若需要提权，必须在停止旧服务前提示，用户取消则中止。迁移标记存在时重装不重复导入；用户选择“重新导入”需二次确认。旧 `.env` 里的密钥由迁移模块通过一次性通道交给宿主编排器写入 DPAPI，不复制明文文件。

**NapCat 生命周期**：v1 sidecar 检测已有 NapCat HTTP 端点；已运行则附着，不接管。未运行且配置了路径时，sidecar 启动旧安装的 `desktop-qq-framework` 可执行文件作为子进程，并在桌宠退出时只停止自己启动的 NapCat；不结束 QQ 桌面端。若 NapCat 是外部进程，退出时不动它。作业对象是否包含 NapCat 由“是否由 sidecar 启动”决定，测试覆盖两种路径。

**配置与密钥**：非密钥设置写入插件数据目录；web token、NapCat/OneBot token、模型密钥、推送通道 token（WxPusher/ServerChan/PushPlus/webhook）和学习通 Cookie 进入宿主按插件隔离的 DPAPI 密钥库。`GET /api/settings` 必须过滤这些字段，不回传明文；`POST /api/settings` 拦截旧服务对密钥、Cookie 和推送 token 的落盘写入。sidecar 启动时通过 stdin 接收密钥，不写明文 `.env`。

**迁移**：读取旧安装的 `.env` 定位数据目录；迁移 `digest.sqlite3`、`source-media/index.sqlite3` + `*.blob`、`files/`、可选历史 `snapshots/`、`napcat/`、`napcat-profile/`（登录态）、`state.json`、`messages.jsonl`、`digests.jsonl`、`qrcode.png`；`chaoxing.cookie` 只导入宿主密钥库，不复制明文；`.env` 非密钥设置导入插件配置，密钥和推送 token 进入 DPAPI，不复制明文。不迁移 `updates/`、`logs/`、tunnel/pair/calendar 数据。预检两个 SQLite、WAL、媒体索引、blob、磁盘空间和端口；让旧 launcher 优雅退出；禁用旧自启动/看门狗并记录原状态；确认 PID 消失、8766 空闲；用 SQLite 备份 API 导出两个库；复制媒体和配置；校验任务数、最大 ID、blob 数、媒体抽检；原子切换；启动新 sidecar；健康检查；写迁移标记。迁移完成前不启动新 sidecar；失败按 CUJ 6 回滚；旧安装冻结，不双写；回滚前提供 JSON/CSV 导出。

### 8. AI 复盘插件（v1.1）

v1 不交付复盘插件。v1.1 的 sidecar 由现有 Rust 的 `coach`、`coach_insights`、`coach_ai`、`templates` 模块拆成独立二进制，暴露 JSON-RPC：`snapshot`、`insights`、`prepare`、`send`、`discard`、`templates.*`。它只读打开 ZCode SQLite，写操作一律拒绝。插件 UI 复用现有复盘界面，独立窗口由宿主创建；模型配置和密钥属于复盘插件。模板、偏好以及侧栏隐藏项从旧数据迁移到插件数据目录；宿主在 v1.1 首次启动时读取旧 localStorage 键 `coach.sidebar.visibility.v1`、`coach.quiz.history`，通过一次性 RPC 写入插件设置，插件 webview 不读宿主 localStorage。

### 9. 安全、隐私与限制

| 威胁 | 缓解 |
|---|---|
| 恶意插件 UI 调用 Tauri | 独立 webview；单独 capability 只允许 `plugin_rpc`；宿主签发会话令牌并绑定 pluginId；窄 RPC |
| 恶意 sidecar 读本机数据 | 无法沙箱；官方商店只收官方 sidecar；本地安装默认关闭、红色警告、哈希和权限展示；不自动更新 |
| 包被替换 | 包 SHA-256；内置目录随应用发布；原子安装和回滚 |
| 密钥泄露 | 宿主 DPAPI 按插件隔离；仅 stdin 注入；日志脱敏；UI 只读 `hasKey`；备份默认不含密钥 |
| 竞态/半安装 | staging、全局锁、原子切换、失败回滚 |
| 旧服务双写 | 迁移后冻结旧安装；检测端口冲突；回滚恢复快照，不合并 |

明确限制：sidecar 以当前用户权限运行，宿主不能限制它读文件、读其他插件数据或访问网络；DPAPI 只防离线窃取，不防同用户进程。官方收录只表示清单、来源、构建和基本行为经过检查，不是安全审计。本地安装的插件由用户承担风险。

### 10. 可观测性与运维

插件状态页显示：版本、来源（官方/本地）、安装时间、包哈希、权限、sidecar 状态、上次健康检查、最近错误、数据目录、日志入口。支持包包含脱敏日志、清单、版本和环境信息，不含密钥、消息正文或用户待办内容。v1 不做远程撤销。

性能目标（实现后实测，不作为承诺）：待办 sidecar 3 秒内就绪；看板首屏 1 秒内出现；单个 sidecar 常驻内存目标低于 150 MB；安装包总大小目标 ≤120 MB（实测后调整）；165 MB 数据迁移目标 60 秒内完成。

### 11. 测试与验证

- **单元**：清单校验、版本范围、权限映射、RPC 身份与会话令牌、路径逃逸、迁移计数、设置持久化。
- **集成**：stub sidecar 启停/崩溃/挂起/拒绝退出；恶意 fixture 插件尝试调用 Tauri、读别的插件设置、逃出插件目录；安装/更新/回滚/卸载状态机。
- **迁移**：真实数据副本 dry-run；WAL、两个 SQLite、blob、`files/`、`snapshots/`、`napcat/`、磁盘不足、源库损坏、端口占用、旧服务拒绝退出。
- **管理面**：端点白名单的允许/拒绝矩阵；tunnel/pair/update/napcat-install 返回 404；旧页面在插件窗口内可加载。
- **实机**：干净 Windows 虚拟机安装、启动、崩溃、卸载；连续启停 10 次无孤儿；真实鼠标操作待办。
- **构建**：`npm --prefix DC run build`、`cargo test --manifest-path DC/src-tauri/Cargo.toml`、Python 测试从 `NH` 目录运行；每阶段记录证据。

## Alternatives Considered

### Alternative A: 保持编译期静态插件，整包发版

* **Pros**：改动最小；没有下载代码的攻击面；不需要清单、签名、安装器和 sidecar 监督；现有前端和 Rust 测试继续有效。
* **Cons**：新增插件必须修改桌宠源码并整包发版；第三方作者无法独立交付；无法做到“商店安装后入口才出现”；待办和复盘仍然和宿主同生命周期。
* **Reason for Rejection**：作者要求待办与复盘成为可独立安装的插件，并允许第三方按契约开发、从 GitHub 自行安装。静态方案无法满足这个目标，只保留为回退方案。

### Alternative B: 同 webview 动态加载 ESM

* **Pros**：复用现有 React 组件和样式；开发体验最简单；不需要 iframe 通信和自定义协议；包体积最小。
* **Cons**：插件与宿主同文档、同权限；下载的插件可以调用 `lib.rs` 注册的全部 Tauri 命令、读宿主 DOM、读其他插件设置；CSP 已允许 `ipc:`；无法防止恶意插件。
* **Reason for Rejection**：评审确认这不是权限边界。只适合内置官方代码，不适合下载插件。

### Alternative C: 每个插件起本地 HTTP UI

* **Pros**：插件可以用任意框架；开发和调试接近普通 Web 应用；不需要自定义协议；天然跨语言。
* **Cons**：每个插件重新引入端口、token、CORS 和本地攻击面；端口冲突和防火墙问题回归；UI 与宿主外框、主题、焦点难以统一。
* **Reason for Rejection**：v1 不做。待办 sidecar 继续保留 HTTP API 作为内部兼容层，但插件 UI 不直接连接它，统一走宿主 RPC。

### Alternative D: 共用壳层模型服务

* **Pros**：用户只配置一次；两个插件共享 endpoint/key/model；减少重复设置页和密钥管理。
* **Cons**：与“每个插件各自配置模型”的决定冲突；卸载一个插件时共享配置的归属不清；一个插件的模型变更会影响另一个；插件无法独立选择 provider。
* **Reason for Rejection**：作者明确要求各插件独立配置。宿主只代管密钥，不提供共享模型选择。

### Alternative E: 原地接管旧群务台安装目录

* **Pros**：不需要复制 165 MB 数据；旧服务和插件共享同一份库；迁移步骤最少。
* **Cons**：用户已选择复制到插件数据目录；原地接管难以回滚；旧程序更新或卸载可能破坏插件数据；两套进程容易同时写同一库。
* **Reason for Rejection**：作者要求复制迁移并保留旧安装用于回滚。原地接管无法满足回滚语义。

### Alternative F: 官方商店收录第三方 sidecar

* **Pros**：第三方插件可以被发现和一键安装；生态扩展最快；用户可以少一步手动下载。
* **Cons**：sidecar 以用户权限运行，无法沙箱；商店收录会被用户当成安全背书；需要持续审核每个 exe 和每次更新；恶意插件可以读取微信数据、ZCode 库和密钥。
* **Reason for Rejection**：作者决定采用 DeepSeek Harness 式的手动安装：第三方插件自己从 GitHub 或本地文件安装，不上架官方商店。v1 官方商店只列待办；复盘 v1.1 再上架。

### Alternative G: 自建商店服务端

* **Pros**：目录可以动态更新；可以做搜索、下载统计、灰度发布和远程撤销；插件上架不需要发版。
* **Cons**：需要服务器、域名、证书、运维和账号体系；与“不用云服务器”的约束冲突；服务端成为单点和攻击目标。
* **Reason for Rejection**：作者要求暂不使用云服务器。v1 改为随应用发布的内置静态目录 + 本地包；v1.1 再评估远程目录和撤销。

### Alternative H: 宿主提供通用只读 SQLite 能力，复盘不搬 sidecar

* **Pros**：不用搬约 8700 行 Rust/TS；复盘插件只做 UI 和分析；实现快；宿主可以复用一个通用能力。
* **Cons**：宿主保留一个很强的通用数据库能力；其他插件会要求同样权限；“只读查询”很难限制能读哪些表；宿主不再是纯宿主；ZCode 数据暴露面扩大。
* **Reason for Rejection**：作者选择复盘插件携带 sidecar。宿主只负责窗口和 RPC，不保留 ZCode 专用或通用数据库命令。

### Alternative I: sidecar 作为 Windows 服务或计划任务，桌宠退出后继续运行

* **Pros**：桌宠退出后仍能采集；看板不会因为关闭桌宠而停止更新；更接近旧群务台的后台服务形态。
* **Cons**：违反“sidecar 跟随桌宠”的决定；需要服务安装、权限、开机自启、托盘停止入口和孤儿清理；用户更难彻底关闭；卸载和更新更复杂。
* **Reason for Rejection**：作者选择跟随桌宠。关闭窗口等于收进托盘，退出桌宠等于停止采集；界面必须写清这个语义。

### Alternative J: 从 GitHub 源码安装并在用户机器上构建

* **Pros**：仓库可以直接作为分发单位；不需要预构建产物；开发者改完代码即可安装。
* **Cons**：需要在用户机器上安装 Node/Rust/Python 工具链；构建脚本以用户权限执行；构建结果不可复现；GitHub 源码安装经常缺少构建产物；安装时间和失败率都高。
* **Reason for Rejection**：只接受预构建产物。v1 只支持本地 zip/tarball；GitHub 链接安装放到 v1.1。不在用户机器上运行构建脚本。这与 DeepSeek Harness 的“GitHub 源码安装不跑构建脚本”教训一致。

### Alternative K: 待办与复盘合并为一个插件

* **Pros**：一次安装得到两个功能；共享设置入口和模型配置；版本绑定，不会出现宿主 API 只兼容其中一个的情况。
* **Cons**：与“独立插件”的决定冲突；用户不能只装待办；复盘升级会牵动待办；权限和故障边界混在一起；卸载会同时移除两个功能。
* **Reason for Rejection**：作者明确选择两个独立插件，各自安装、升级、卸载、配置模型。

--------------------------------------------------------------------------------

## Non-Functional Requirements

**安全与隐私**：插件 UI 与宿主隔离；RPC 绑定 pluginId 和会话令牌；密钥只进宿主 DPAPI 库，UI 只读 `hasKey`；日志和支持包脱敏；内置目录随应用发布，包校验 SHA-256；本地安装显式警告。sidecar 无法被宿主沙箱，必须在安装页说明。

**性能**：待办 sidecar 3 秒内就绪，复盘 sidecar（v1.1）2 秒内就绪；看板首屏 1 秒内出现；单个 sidecar 常驻内存目标低于 150 MB；安装包总大小目标 ≤120 MB（实测后调整）；165 MB 数据迁移目标 60 秒内完成。以上为实现后实测目标，不作为对外承诺。

**兼容性**：v1 仅支持 Windows 10/11 x64 和当前 WebView2；清单用 `schemaVersion`、`engines.pet`、`engines.api` 和 `data.version` 四轴校验；不兼容时禁用插件并保留数据。

**发布与回滚**：插件安装/更新使用 staging、原子切换和 `current.json`；数据备份由插件负责；失败自动回滚版本；迁移是一次性切换，旧安装冻结，回滚恢复旧快照并先导出新数据。

**可访问性**：插件窗口必须支持键盘焦点、Tab 顺序、Escape 关闭和可见焦点环；宿主外框提供插件名、版本和权限入口；尊重 `prefers-reduced-motion`。

**可观测性**：插件状态页显示版本、来源、哈希、权限、sidecar 状态、最近错误、数据目录和日志；支持包不包含密钥、消息正文或待办内容。

## Additional Resources

* [concepts_brief.md](concepts_brief.md)（头脑风暴定稿）
* [pluginization-context.md](G:/有趣的小项目/待办创建/desktop-companion/docs/designs/pluginization-context.md)（七视角评审上下文）
* `desktop-companion/docs/designs/desktop-companion.md`（现有插件协议与群务台数据流）
* `desktop-companion/src-tauri/src/{lib,commands,noticehub,coach,coach_insights,coach_ai,llm,templates}.rs`
* `desktop-companion/src/{pet,panel,shell,plugins,coach}/`
* `notice-hub-source/{main.py,packaging,noticehub}/`
* DeepSeek Harness 插件与 bundle 文档、VS Code/Obsidian/Raycast 扩展模型（见评审上下文）

## Future Improvements

* 第三方插件在具备审核能力后进入官方商店；先做“已验证发布者”层，不直接开放所有 sidecar。
* 插件依赖解析、自动更新、评分和搜索。
* 跨平台（macOS/Linux）和真正的 sidecar 沙箱。
* 日历订阅、手机配对、局域网/公网访问的重新设计。
* 插件间受控 RPC 和共享模型 profile。
* 迁移后数据合并工具，替代“回滚丢新数据”。

--------------------------------------------------------------------------------

## Detailed Implementation Plan

> v1 实施范围以 V1 Scope Decision 和 P0–P6 表为准。下列 coach-sidecar、store 签名/撤销、GitHub 链接、iframe 行属于 v1.1+ 候选；v1 只做待办、本地 zip、独立 webview。B1–B9 未修复前不进入编码。

以下路径以工作区根为基准；`DC` 表示 `desktop-companion`，`NH` 表示 `notice-hub-source`。

### 1. 宿主插件系统（Rust）

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/src-tauri/src/plugin_system/mod.rs` | Create | 声明 manifest、installer、store、sidecar、rpc、secrets、paths 子模块；初始化插件管理器。 |
| `DC/src-tauri/src/plugin_system/manifest.rs` | Create（含内联单测） | 解析和校验 `plugin.json`：schemaVersion、反向域名 id、version、engines、entry、contributes、permissions、settings schema、`sidecar.endpoints`、data.version；拒绝绝对路径、`..`、符号链接、函数和未知必填字段；提供 `PluginManifest` 类型和错误枚举。 |
| `DC/src-tauri/src/plugin_system/paths.rs` | Create | 计算 `plugins/<id>/versions/<version>`、`current.json`、`data`、`logs`、staging；原子写指针；校验路径不逃出插件根；不做宿主数据快照。 |
| `DC/src-tauri/src/plugin_system/installer.rs` | Create | v1 本地 zip 安装/更新/回滚/卸载：SHA-256、zip 路径检查、staging、原子切换、`current.json`、保留上一版；不做 journal、宿主数据快照或目录签名；手动安装标记来源和“未验证”。 |
| `DC/src-tauri/src/plugin_system/store.rs` | Create | v1 内置目录解析、semver 兼容、SHA-256、下载/本地包元数据；不做 GitHub 拉取、Ed25519、撤销或 last-known-good；只接受官方条目。 |
| `DC/src-tauri/src/plugin_system/sidecar.rs` | Create | 子进程启动、HTTP 健康检查、作业对象、退避重启、优雅退出、进程树终止、日志捕获和脱敏、单实例锁；v1 不做 stdio 控制通道；端口冲突检测。 |
| `DC/src-tauri/src/plugin_system/rpc.rs` | Create | 版本化 RPC：方法路由、pluginId 与会话令牌绑定、权限检查、超时、错误码；`settings.*`、`secret.*`、`notify`、`window.*`、`sidecar.*`、`sidecar.call`、`plugin.log`。 |
| `DC/src-tauri/src/plugin_system/secrets.rs` | Create | 按 pluginId 命名空间的 DPAPI 密钥库；`has/set/get_for_sidecar`；明文只存在于内存和注入通道；日志永远不打印值。 |
| `DC/src-tauri/src/plugin_system/restore.rs` | Create | 备份恢复 helper：停 sidecar、解包用户选择的备份、原子替换数据、重启 sidecar、校验计数；不通过 sidecar API。 |
| `DC/src-tauri/src/plugin_system/windows.rs` | Create | 通用 `open_plugin_window(pluginId, windowId)`；label 为 `plugin-<hash(id)>-<windowId>`；尺寸、标题、图标来自清单；加载 `http://plugin.localhost/...`；导航守卫和关闭清理。 |
| `DC/src-tauri/src/commands.rs` | Modify | 删除 `open_panel` 的专用逻辑；v1 保留 `open_coach_window`、`open_settings_window` 和 coach 命令到 v1.1；新增 `plugin_install`、`plugin_install_local`、`plugin_update`、`plugin_uninstall`、`plugin_set_enabled`、`plugin_list`、`plugin_open_window`、`plugin_rpc`、`plugin_store_catalog`、`plugin_sidecar_status`、`plugin_sidecar_restart`、`plugin_logs_open`；`plugin_install_github` 在 v1.1。 |
| `DC/src-tauri/src/lib.rs` | Modify | 初始化插件系统；用 `Builder::register_uri_scheme_protocol("plugin", ...)` 注册协议；v1 保留 coach/ai/model/templates 命令，删除 `noticehub_request`、`read_task_media`；v1.1 插件上线后再移除 coach 命令；配置 AppManifest 权限。 |
| `DC/src-tauri/src/noticehub.rs` | Delete | v1 由待办 sidecar 接管；删除宿主对旧安装 `.env` 的自动 token 回退和任意回环端口代理。 |
| `DC/src-tauri/src/coach.rs` | Move (v1.1) | 迁到 `DC/coach-sidecar/src/`；v1 保留内置复盘，不移动。 |
| `DC/src-tauri/src/coach_insights.rs` | Move (v1.1) | 同上。 |
| `DC/src-tauri/src/coach_ai.rs` | Move (v1.1) | 同上；模型密钥改为 sidecar 启动时注入。 |
| `DC/src-tauri/src/templates.rs` | Move (v1.1) | 同上；模板存储归复盘插件数据目录。 |
| `DC/src-tauri/src/llm.rs` | Modify | v1 保留给内置复盘过渡使用；抽出的 DPAPI 原语供宿主密钥库复用；v1.1 复盘迁移后删除模型调用逻辑。 |
| `DC/src-tauri/src/window.rs` | Modify | 保留桌宠/托盘能力；移除 coach/settings 专用窗口尺寸和路由。 |
| `DC/src-tauri/Cargo.toml` | Modify | 增加 `zip`、`semver`、`sha2`（已有）、`tempfile`（测试）等依赖；启用 `windows` crate 的 `Win32_System_JobObjects`、`Win32_System_Threading`；v1 不引入 ed25519，不声明 coach workspace。 |
| `DC/src-tauri/tauri.conf.json` | Modify | CSP 允许 `http://plugin.localhost`；协议本身在 `lib.rs` 的 Builder 注册；窗口配置改为运行时创建。 |
| `DC/src-tauri/build.rs` | Modify | 使用 `tauri_build::try_build` + `AppManifest::new().commands(&[...])` 生成 app 命令权限；否则 capability 挡不住 `generate_handler!` 命令。 |
| `DC/src-tauri/permissions/app.toml` | Create | 声明 `allow-plugin-rpc` 和现有命令的 allow 项；插件窗口只允许 `allow-plugin-rpc`，pet/panel/coach/settings 显式允许各自命令。 |
| `DC/src-tauri/capabilities/default.json` | Modify | 为 pet/panel/coach/settings 显式列出所需 app 命令；启用 AppManifest 后不能依赖默认放行。 |
| `DC/src-tauri/capabilities/plugins.json` | Create | 插件窗口专用 capability：`windows: ["plugin-*"]`，只允许窗口基础操作和 `allow-plugin-rpc`；不混用 `default.json`。 |

### 2. 宿主前端

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/src/shell/pluginTypes.ts` | Modify | 用清单派生类型替换 `PetPlugin`：`InstalledPlugin`、`PluginContribution`、`PluginSettingsSchema`、`PluginRpc`、`PluginPackage`。 |
| `DC/src/shell/pluginRegistry.ts` | Modify | 从宿主 `plugin_list` 读取已安装插件；逐插件容错；按 `contributes.menu.order` 排序；`ID_RE` 允许反向域名中的点号；不再静态导入。 |
| `DC/src/shell/pluginHost.ts` | Create | 插件状态源：加载/刷新列表、启用/禁用、安装/卸载后通知菜单和设置页；提供 React context/hook。 |
| `DC/src/shell/pluginBridge.ts` | Create | 插件 UI 的 RPC 客户端：通过 `plugin_rpc` 调用宿主，携带窗口会话令牌；requestId、超时、错误映射；不做 postMessage/iframe。 |
| `DC/src/shell/shellApi.ts` | Delete | 旧的 `openPanel/notify/getSetting` 便利接口移除；插件只用窗口令牌和 RPC。 |
| `DC/src/shell/ipc.ts` | Modify | 增加插件命令封装；v1.1 移除 `coachApi`、`modelApi`、`requestNoticeHub` 等插件专用调用；v1 保留内置复盘过渡接口。 |
| `DC/src/panel/PanelHost.tsx` | Delete | 不再直接渲染插件 React 组件；待办面板由独立 webview 承载。 |
| `DC/src/App.tsx` | Modify | v1 保留 pet/coach/settings 路由；不新增插件路由，插件由独立 webview 加载自己的 `index.html`；v1.1 移除 coach/settings 专用路由。 |
| `DC/src/pet/PetView.tsx` | Modify | 右键菜单由已安装插件的 `contributes.menu` 生成；删除硬编码待办/复盘；安装/卸载后刷新；坏插件不影响菜单渲染；保留现有拖动、菜单焦点和键盘行为。 |
| `DC/src/pet/PetSettings.tsx` | Modify | 通用设置 + 已安装插件区；插件商店入口放在右键菜单（设置面板不重复提供）；删除硬编码“模型设置…”；未安装插件不显示任何插件设置。 |
| `DC/src/settings/PluginStore.tsx` | Create | 官方目录：待办条目、本地包安装/更新/卸载、版本和权限、离线状态；不做撤销提示。 |
| `DC/src/settings/PluginDetail.tsx` | Create | 插件详情：版本、来源、哈希、权限、sidecar 状态、日志、数据目录、卸载时保留/删除数据。 |
| `DC/src/settings/ManualInstall.tsx` | Create | 高级开关、本地 zip/tarball、校验摘要、红色未验证确认、来源记录；GitHub 链接输入在 v1.1。 |
| `DC/src/settings/PluginSettingsForm.tsx` | Create (v1.1) | 按清单 `settings` schema 渲染表单；v1 插件自己管理非密钥设置，宿主只存密钥，此文件不进入 v1。 |
| `DC/src/settings/settings.css` | Create | 商店、详情、手动安装样式；沿用现有蓝色界面。 |
| `DC/src/plugins/index.ts` | Delete | 静态插件数组移除；插件由宿主列表驱动。 |
| `DC/src/plugins/example/index.tsx` | Move | 移到 `DC/plugins/example/`，作为独立示例插件，不随宿主编译。 |
| `DC/vite.config.ts` | Modify | 仅构建宿主应用；不再把插件 HTML 放进主入口。 |
| `DC/vite.plugin-todo.config.ts` | Create | 独立 Vite 构建：root `plugins/todo/ui`，alias `@` 指向 `DC/src`，outDir 用绝对路径 `DC/dist/plugin-ui/todo`，`base: './'`，把 React 和共享 chunk 一起打进输出目录。 |
| `DC/package.json` | Modify | 增加 `build:plugin-todo`、`build:sidecar`、`package:todo` 脚本；把插件 UI 纳入类型检查和构建链。 |
| `DC/plugins/todo/ui/index.html` | Create | 待办插件 UI 入口，加载 `main.tsx`。 |
| `DC/plugins/todo/ui/main.tsx` | Create | 挂载现有 noticehub 组件，初始化 RPC/HTTP 代理、主题和错误边界。 |
| `DC/vite.plugin-coach.config.ts` | Create (v1.1) | 复盘插件独立构建；v1 不进入交付。 |
| `DC/plugins/coach/ui/index.html` | Create (v1.1) | 复盘插件 UI 入口。 |
| `DC/plugins/coach/ui/main.tsx` | Create (v1.1) | 挂载现有 coach 组件和 RPC transport。 |

### 3. 待办插件 UI 与 sidecar

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/src/plugins/noticehub/transport.ts` | Create | 用 `PluginRpc` 替换 `requestNoticeHub`/Tauri invoke；所有请求经宿主代理，token 不出现在 UI。 |
| `DC/src/plugins/noticehub/api.ts` | Modify | 保留任务映射和类型；请求层改为 transport；删除本地 token/base 逻辑。 |
| `DC/src/plugins/noticehub/TaskBoard.tsx` | Modify | 使用 transport；加载/错误/刷新状态；不直接访问 Tauri。 |
| `DC/src/plugins/noticehub/TaskCard.tsx` | Modify | 操作经 transport；删除/完成/恢复失败保留原状态。 |
| `DC/src/plugins/noticehub/settings.tsx` | Modify | 连接状态、插件版本/更新入口、打开管理窗口的按钮；删除用户填写 token 和十页表单。 |
| `DC/src/plugins/noticehub/Management.tsx` | Create | 管理入口列表：来源、白名单、NapCat、学习通、备份、日志、模型、推送、公告、防火墙；点击调用 `window.open` 打开 management 窗口，不实现表单。 |
| `NH/noticehub/web/web_static/page.html` | Modify | 增加 `mode=plugin`：隐藏已砍标签，不加载 `pair.js`，跳过 selfcheck/tunnel/pair/calendar/update 请求；不显示网页导航或外部链接。 |
| `NH/noticehub/web/web_static/js/settings.js` | Modify | plugin 模式只初始化白名单端点；需要 `/api/meta`；不把 token 写入 localStorage 或 URL。 |
| `NH/noticehub/web/web_static/js/guide.js` | Modify | plugin 模式隐藏 onboarding、配对和日历入口。 |
| `DC/src/plugins/noticehub/MigrationWizard.tsx` | Create | 源目录、预检、磁盘需求、计数预览、旧服务停止、进度、失败/回滚、导出入口。 |
| `NH/main.py` | Modify | 增加 `sidecar` 子命令：`sidecar --data-dir ... --log-dir ... --port 8766 --token-stdin --api-only`；不打开浏览器/托盘；只绑 127.0.0.1；暴露 `/api/health`；优雅退出。 |
| `NH/noticehub/bootstrap/cli.py` | Create | 集中解析 sidecar 参数：data/log/port/token stdin/api-only；拒绝未知参数；供 main.py 和测试共用。 |
| `NH/packaging/launcher.py` | Keep | 旧安装冻结，不修改；迁移使用现有退出机制；新插件不依赖旧托盘。 |
| `NH/noticehub/web/webapp.py` | Modify | API-only 模式保留 `mode=plugin` 管理页；关闭 setup/calendar 等非 v1 页面；先解耦 `web_static` 导入期加载；绑定 127.0.0.1。 |
| `NH/noticehub/web/settings_api.py` | Modify | `GET /api/settings` 过滤密钥、Cookie、推送 token；`POST /api/settings` 不把明文写 `.env`/`chaoxing.cookie`，改由宿主密钥库暂存。 |
| `NH/noticehub/delivery/service.py` | Modify | 插件模式生命周期：启动/停止/健康；不依赖托盘；退出时释放 8765/8766。 |
| `NH/noticehub/bootstrap/settings.py` | Modify | 从注入的 JSON/stdin 读取非密钥设置；密钥由宿主注入；不读环境变量；解析 `QQ_DIGEST_DATA_DIR`/`NOTICEHUB_DATA_DIR`/`NOTICEHUB_ENV`。 |
| `NH/noticehub/napcat_lifecycle.py` | Create | 检测已有 NapCat 端点；已运行则附着，不接管；未运行且配置路径时启动旧 `desktop-qq-framework`，只停止自己启动的进程，不结束 QQ 桌面端。 |
| `NH/noticehub/migration/__init__.py` | Create | 迁移模块入口。 |
| `NH/noticehub/migration/legacy.py` | Create | 检测旧安装、解析 `.env`、停止旧 launcher、禁用自启动/看门狗并记录原状态、SQLite backup API、复制媒体/配置、把模型/推送 token/学习通 Cookie 导入宿主密钥库、写迁移标记。 |
| `DC/src-tauri/src/plugin_system/legacy_restore.rs` | Create | 迁移回滚：停新 sidecar、恢复旧自启动、重启旧服务、校验计数；不依赖新 sidecar，不合并切换后的数据。 |
| `NH/noticehub/migration/verify.py` | Create | 任务计数、最大 ID、blob 数、媒体抽检、schema 版本和磁盘检查。 |
| `NH/noticehub/migration/export.py` | Create | 回滚前导出 JSON/CSV；不合并。 |
| `NH/packaging/noticehub-sidecar.spec` | Create | PyInstaller one-folder；入口 `main.py sidecar`；沿用现有 spec 的 `collect_all` 处理 PIL/pypdfium2/web_static；输出 `bin/noticehub-sidecar/noticehub-sidecar.exe`；构建脚本复制到插件 `bin/`。 |
| `NH/requirements-sidecar.txt` | Create | sidecar 运行时依赖清单。 |
| `NH/tests/test_migration.py` | Create | 两个 SQLite、WAL、blob、`.env`、磁盘不足、源库损坏、端口占用、旧服务拒绝退出。 |
| `NH/tests/test_api_only.py` | Create | 无网页路由、回环绑定、token、health、优雅退出。 |
| `NH/tests/test_napcat_lifecycle.py` | Create | 附着外部 NapCat、启动自有 NapCat、退出只停自有进程、QQ 桌面端不被结束。 |
| `NH/tests/test_routes.py` | Modify | 更新 GET/POST 计数和 `BASELINE_POST` 精确集合；关闭的页面/端点改为预期 404。 |
| `NH/tests/test_webapp.py`、`test_service.py`、`test_main.py` | Modify | 断言 `main.py sidecar` 子命令、回环绑定、无托盘/网页；更新受影响的路由和启动参数；旧 launcher 不改，不再要求 launcher 测试改动。 |

### 4. 复盘 sidecar 与 UI（v1.1）

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/coach-sidecar/Cargo.toml` | Create (v1.1) | 独立 crate，单独构建；不加入 `src-tauri` workspace，避免 v1 构建链分叉。 |
| `DC/coach-sidecar/src/main.rs` | Create | stdio JSON-RPC 服务；启动健康检查；优雅退出；只读 DB。 |
| `DC/coach-sidecar/src/protocol.rs` | Create | 请求/响应类型、错误码、版本；与宿主 RPC 解耦。 |
| `DC/coach-sidecar/src/db.rs` | Create | 只读打开 ZCode SQLite；`PRAGMA query_only`；路径校验；busy/missing/incompatible 错误。 |
| `DC/coach-sidecar/src/insights.rs` | Create | 从 `coach.rs`/`coach_insights.rs` 迁移快照和分析逻辑。 |
| `DC/coach-sidecar/src/ai.rs` | Create | 从 `coach_ai.rs` 迁移预览/发送/丢弃；模型密钥从启动注入读取；日志脱敏。 |
| `DC/coach-sidecar/src/templates.rs` | Create | 从 `templates.rs` 迁移模板存储；数据目录由宿主分配。 |
| `DC/coach-sidecar/tests/fixture.rs` | Create | fixture DB 的快照/分析/错误测试；模型 mock。 |
| `DC/src/coach/transport.ts` | Create | 用 `PluginRpc` 替换 `coachApi`/`modelApi`；保留类型和错误映射。 |
| `DC/src/coach/CoachView.tsx` | Modify | 使用 transport；关闭后重开查询结果保持；加载/错误状态；不直接 invoke。 |
| `DC/src/coach/tabs.tsx` | Modify | 使用 transport；模板、AI 预览、证据跳转不变；`coach.quiz.history` 从宿主 localStorage 迁移到插件设置。 |
| `DC/src/coach/shared.tsx` | Modify | 使用 transport 的错误/模型状态；不直接读 Tauri。 |
| `DC/src/coach/SettingsView.tsx` | Modify | 模型配置写入插件设置和宿主密钥库；只显示 `hasKey`。 |
| `DC/src/coach/hiddenEntries.ts` | Modify | 独立 webview 的 localStorage 与宿主隔离；改为插件设置 RPC；首次运行从宿主旧 key 迁移。 |
| `DC/src/coach/CoachView.test.tsx` | Modify | mock transport；新增窗口/沙箱设置持久化测试。 |
| `DC/src/coach/TemplatesTab.test.tsx` | Modify | mock transport；模板迁移测试。 |
| `DC/src/coach/SettingsView.test.tsx` | Modify | mock 密钥库；验证不回显明文。 |

### 5. 官方插件包、商店与文档

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/plugins/todo/plugin.json` | Create | 待办清单 v1：id、version、engines、entry、contributes、permissions、可选 settings、`sidecar.endpoints`、data.version；id 用反向域名。 |
| `DC/plugins/coach/plugin.json` | Create (v1.1) | 复盘清单；v1 不进入商店。 |
| `DC/plugins/todo/README.md` | Create | 安装、迁移、数据位置、回滚、权限说明。 |
| `DC/plugins/coach/README.md` | Create (v1.1) | 安装、模型配置、只读范围、模板迁移。 |
| `DC/scripts/build-plugin.mjs` | Create | 组装 `plugin.json`、`ui/`、`bin/`、LICENSE；把 `DC/dist/plugin-ui/todo` 复制为包内 `ui/`；计算 SHA-256；输出 zip。 |
| `DC/scripts/build-sidecar.mjs` | Create | 调用 PyInstaller 生成 one-folder，复制到 `plugins/todo/bin/noticehub-sidecar/`；校验入口 exe 存在。 |
| `DC/scripts/verify-plugin-package.mjs` | Create | CI/发布前校验清单、路径、哈希、入口、sidecar、用户数据残留。 |
| `DC/scripts/generate-catalog.mjs` | Create | 从插件包生成目录 JSON；只允许官方 id；写入下载地址、大小、哈希、权限、native 标记。 |
| `DC/scripts/sign-catalog.mjs` | Create (v1.1) | Ed25519 签名；v1 不进入交付。 |
| `DC/store/catalog.json` | Create | 一个官方待办条目；版本、SHA-256、大小、权限、native 标记；无撤销列表。 |
| `DC/store/catalog.sig` | Create (v1.1) | 目录签名；v1 不用。 |
| `DC/store/README.md` | Create | 收录规则、审核清单、本地安装边界；v1 不做签名/撤销。 |
| `DC/docs/plugin-api.md` | Create | 第三方开发文档：清单、RPC、权限、UI 打包、sidecar、版本兼容。 |
| `DC/docs/plugin-store.md` | Create | 目录格式、发布、离线行为；v1 不做签名/撤销。 |
| `DC/docs/plugin-migration.md` | Create | 旧群务台迁移、校验、回滚、导出。 |
| `DC/docs/plugin-security.md` | Create | 威胁模型、sidecar 限制、手动安装风险、密钥处理。 |
| `DC/README.md` | Modify | 更新架构、构建、插件开发、商店和迁移说明。 |
| `DC/PRODUCT.md` | Modify | 产品范围改为插件宿主；移除内置待办/复盘描述。 |
| `DC/docs/designs/desktop-companion.md` | Modify | 更新插件协议、窗口、数据流；标注旧静态插件章节为历史。 |
| `docs/notice-hub-使用说明.md` | Modify | 不再提供网页；改为插件安装、迁移、回滚和日志入口。 |

### 6. 测试、fixture 与验收

| 文件 | 动作 | 变更与理由 |
|---|---|---|
| `DC/src-tauri/tests/plugin_install.rs` | Create | 本地安装/更新/回滚/卸载；损坏包；磁盘不足；并发锁；不测签名。 |
| `DC/src-tauri/tests/plugin_store.rs` | Create | 内置目录解析、版本范围、SHA-256、离线/损坏包；不测签名/撤销。 |
| `DC/src-tauri/tests/sidecar_supervisor.rs` | Create | stub sidecar 崩溃/挂起/拒绝退出；作业对象；10 次启停无孤儿。 |
| `DC/src-tauri/tests/plugin_windows.rs` | Create | label 编码、`http://plugin.localhost` 路径、导航守卫、capability 只允许 `plugin_rpc`。 |
| `DC/tests/fixtures/plugins/malicious/` | Create | 恶意 UI：尝试 Tauri IPC、读 parent、读别的插件设置、逃出目录；期望全部被拒。 |
| `DC/tests/fixtures/plugins/stub-sidecar/` | Create | 测试用 sidecar：正常、崩溃、挂起、拒绝退出、端口冲突。 |
| `DC/tests/fixtures/legacy-noticehub/` | Create | 合成旧数据：两个 SQLite、WAL、blob、`files/`、`.env`；不含真实用户数据。 |
| `DC/src/shell/pluginHost.test.ts` | Create | 列表刷新、坏插件隔离、菜单贡献排序、启用/禁用。 |
| `DC/src/settings/PluginStore.test.tsx` | Create | 安装/更新/卸载、离线、版本不兼容；不测撤销。 |
| `DC/src/settings/ManualInstall.test.tsx` | Create | 高级开关、本地文件、哈希/权限展示、拒绝官方 id 前缀。 |
| `DC/src/pet/PetView.test.tsx` | Modify | 动态菜单、未安装无入口、安装后出现、坏插件不影响其他项。 |
| `DC/src/pet/PetSettings.test.tsx` | Modify | 动态插件设置区、商店入口、未安装不显示。 |
| `DC/src/plugins/noticehub/*.test.tsx` | Modify | transport mock；管理页、迁移向导、失败保留。 |
| `DC/src/shell/pluginRegistry.test.ts` | Modify | 动态注册、坏插件隔离、ID_RE 允许反向域名。 |
| `DC/src/shell/pluginBridge.test.ts` | Create | RPC 会话令牌、超时、错误映射、拒绝伪造 pluginId。 |
| `DC/src/shell/shellApi.test.ts` | Delete | 旧接口删除，由 pluginBridge 测试替代。 |
| `DC/src/plugins/noticehub/api.test.ts` | Modify | 代理/`sidecar.call` 的端点白名单；拒绝非 v1 路径。 |
| `DC/src/coach/hiddenEntries.test.ts` | Modify | 设置 RPC 持久化；旧 localStorage 迁移；quiz 历史迁移。 |
| `DC/nh-tmp/plugin-e2e.ps1` | Create | Windows 实机：安装、启动、崩溃、卸载、10 次启停、日志、无孤儿。 |
| `DC/nh-tmp/plugin-migration-fixture.py` | Create | 生成合成旧库/WAL/blob；迁移和回滚 dry-run。 |
| `.project-to-act/PROJECT_ACCEPTANCE.md` | Modify | 实现完成后记录新证据、测试命令、已知限制。 |

### 7. 实施顺序与依赖

| 阶段 | 交付 | 依赖 | 退出标准 |
|---|---|---|---|
| P0 | 独立 webview + capability + 会话令牌 spike；stub sidecar 启停；SQLite 备份 dry-run | 无 | 恶意 fixture 不能触达 Tauri；宿主被杀零残留；备份计数一致；label/协议方案确认 |
| P1 | 宿主插件系统：清单、注册表、RPC、设置、动态菜单/设置页、内置目录 | P0 | 坏插件只禁用自身；设置重启不丢；未授权 RPC 被拒 |
| P2 | sidecar 监督与密钥库：作业对象、健康、退避、日志、stdin 注入 | P1 | 崩溃循环隔离；10 次启停无孤儿；密钥不进日志 |
| P3 | 本地安装器：staging、SHA-256、原子切换、current 指针、保留上一版、卸载 | P1/P2 | 本地 zip 装/更/滚/卸端到端；损坏包被拒；失败回滚 |
| P4a | 待办看板、sidecar、迁移向导、导出/回滚 | P2/P3 | 真实副本迁移计数/媒体一致；回滚恢复旧服务；重装不重复导入 |
| P4b | 管理页嵌入、端点白名单、扫码/备份/日志/模型/推送/公告 | P4a | 白名单端点逐项请求/响应测试通过；管理页加载后非白名单请求为 0；非 v1 路由返回 404 |
| P5 (v1.1) | 复盘 sidecar、UI、模板/隐藏项迁移；GitHub 链接安装 | P1–P4a | 复盘窗口可用；模型隔离；链接安装有来源记录 |
| P6 | 文档、加固、Windows VM 验收、证据 | P3–P4b | 本地样例插件可装；支持包脱敏；无孤儿；测试退出码 0 |

### 8. Verification Plan

* **编译**：`npm --prefix DC run build`；`cargo test --manifest-path DC/src-tauri/Cargo.toml`；Python 测试从 `NH` 目录运行并设置 `PYTHONPATH`。
* **前端**：`npm --prefix DC test` 以退出码为准；新增 pluginHost、PluginStore、ManualInstall、迁移向导、plugin_windows 测试；不写死测试数量。
* **Rust**：manifest/installer/sidecar 单元与集成测试；每个状态点 kill 后恢复；版本范围与端点白名单矩阵。
* **Python**：API-only、迁移、备份/恢复、端点白名单、失败分支；合成旧库 fixture；不读写真实用户数据。
* **安全**：恶意插件 fixture；zip-slip；路径逃逸；RPC 会话令牌伪造；密钥日志扫描；本地安装官方 id 前缀拒绝。
* **实机**：干净 Windows 10/11 x64 虚拟机；安装待办插件；真实鼠标操作看板和管理页；连续启停 10 次；卸载；本地安装一个示例插件。
* **迁移**：现有安装的副本上 dry-run；核对任务数、最大 ID、blob 数、媒体抽检；模拟旧服务拒绝退出、磁盘不足、端口占用、新 sidecar 启动失败；回滚后旧服务计数一致；回滚前导出可用。
* **性能**：记录 sidecar 就绪时间、看板首屏、常驻内存、安装包大小、迁移耗时；未达标时记录原因，不修改验收口径掩盖。
* **证据**：每阶段把命令、退出码、哈希、截图/日志路径写入 `.project-to-act/PROJECT_ACCEPTANCE.md`；未实测的项目明确写“未验证”。

### 9. Acceptance Matrix

| 目标 | 验证 | 通过条件 |
|---|---|---|
| 插件宿主 | 安装/卸载待办、坏插件 fixture | 菜单和设置入口正确出现/消失；坏插件只禁用自身 |
| 待办 v1 | 本地 zip 安装、版本切换、卸载 | 安装/更新/卸载端到端成功；复盘不在 v1 商店 |
| 官方目录 | 内置目录解析、SHA-256、离线 | 只列待办；损坏包被拒；离线可浏览，安装需包 |
| 管理面 | 端点白名单、`page.html?mode=plugin` | 白名单端点可用；非 v1 路由 404；页面无越权请求 |
| 迁移 | 合成旧库 dry-run、真实副本 | 计数/最大 ID/blob/媒体一致；旧服务冻结；回滚可恢复 |
| UI 隔离 | 恶意 fixture、会话令牌伪造、导航逃逸 | 无法调用 Tauri、读宿主 DOM/别的插件 UI；逃逸被拦 |
| sidecar | 10 次启停、崩溃、端口冲突、NapCat 附着/自有 | 无孤儿进程；失败可提示；不误杀 QQ |
| 密钥 | 日志扫描、UI 只读 `hasKey` | 日志 0 命中；插件数据/备份不含明文密钥 |
| 测试基线 | `npm test`、`cargo test`、Python 测试 | 退出码 0；路由计数更新；证据已记录 |
