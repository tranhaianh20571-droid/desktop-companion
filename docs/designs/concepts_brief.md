# 桌宠插件化与官方插件商店

* **Author:** tranhaianh20571-droid
* **Date:** 2026-11-20

## Overview

把现在独立的群务台待办和内置的 AI 协作复盘改成桌宠的两个独立插件。桌宠只做插件宿主：右键菜单、设置页和窗口都由已安装插件生成；未安装时没有待办或复盘入口。群务台不再提供网页和托盘，待办插件携带采集器与看板。官方商店只收录两个官方插件，二者只上架、不预装；第三方插件不上架，用户自行从 GitHub 下载或输入仓库地址安装，安装时标记为未验证。每个插件自己配置模型；插件可以携带后台组件，后台组件随桌宠启动和退出。首次安装待办插件时，把本机现有群务台数据复制到插件数据目录，插件包本身不含任何用户数据。

目标不是做一个通用应用平台，而是让两个官方插件能独立安装、升级、卸载，并为将来第三方插件留下可验证的契约。

## Analysis

### 1. 阻断项：现有 webview 不是插件边界

现状把插件 React 组件直接渲染进桌宠 webview（`src/panel/PanelHost.tsx`），CSP 允许 `ipc:` 和 `http://ipc.localhost`（`src-tauri/tauri.conf.json`）。`shellApi` 只是便利封装，不是权限系统；`getSetting(pluginId, key)` 接受调用方传入的任意插件 ID，没有绑定调用者身份。下载来的插件如果进入同一个 webview，可以直接调用 `lib.rs` 注册的 Tauri 命令，包括 `noticehub_request`、`read_task_media`、`coach_snapshot`、`quit_app` 等。哈希和商店收录都不能阻止这件事。

结论：外部插件不能进入当前 `PanelHost`。插件 UI 必须在沙箱 iframe 或独立 webview 中运行，宿主只通过窄的、带版本的 RPC 暴露能力，并由宿主绑定插件身份。沙箱 iframe 在 WebView2 上的资源加载、CSP、焦点、`localStorage`、`window.parent` 和 Tauri IPC 可见性必须先用 spike 验证；失败则退回独立 webview + 单条 `plugin_rpc`，绝不退回同 webview。

### 2. 阻断项：sidecar 的信任无法用哈希解决

sidecar 是以当前用户权限运行的普通 Windows 进程。宿主可以用作业对象保证它随桌宠退出，但不能阻止它读文件、读 ZCode 数据库、访问网络或修改注册表。SHA-256 只能证明文件完整，不能证明安全；官方收录也不是安全审计。手动安装一个含 exe 的 zip，等于让用户以自己权限运行未审计代码。

结论：v1 商店只收官方插件；第三方插件不上架，只通过 GitHub 仓库或本地文件手动安装。手动安装放在默认关闭的高级开关后面，显示发布者、哈希、权限和“包含本机程序，桌宠无法沙箱限制”，不自动更新，禁止占用 `com.desktopcompanion.*` 前缀。UI-only 插件可以更开放，但仍需沙箱和权限声明。

### 3. 阻断项：数据迁移不是复制目录

旧群务台的数据目录不一定在安装目录，launcher 会按 `.env` 的 `QQ_DIGEST_DATA_DIR` 解析。主库 `data/digest.sqlite3` 和媒体索引 `data/source-media/index.sqlite3` 是两个 SQLite；媒体是内容寻址的 blob，另有 `data/files`；`.env` 含 web token、模型密钥、群白名单和平台开关。旧服务仍在运行时直接复制 SQLite/WAL 会得到坏快照；复制后如果旧服务继续写，两份库会分叉。

迁移必须是一次性事务：读取 `.env` 定位源目录 → 预检完整性、计数、磁盘和端口 → 让旧服务优雅退出 → 用 SQLite 备份或 `VACUUM INTO` 导出两个库 → 复制媒体和配置 → 校验任务数、最大 ID、blob 数、媒体抽检 → 原子切换 → 启动新 sidecar → 健康检查 → 写迁移标记。任何一步失败，旧服务保持原状；切换后失败则停新 sidecar、恢复旧自启动、重启旧服务。回滚恢复迁移时的旧快照，不合并切换后的新数据；回滚前提供手动导出 JSON/CSV，并在迁移向导里提前写明。

旧安装保留但冻结，避免双写。迁移逻辑归待办插件或其 sidecar，宿主只提供目录选择、一次性读权限、进度显示和回滚编排，不提供通用的“杀任意进程”API。

### 4. 阻断项：插件契约和宿主职责尚未定义

当前 `PetPlugin` 没有清单、版本、权限、外部加载、安装卸载；`PanelHost` 传入空设置；`shellApi` 没有 `setSetting`；`PetView` 在模块加载时计算启用插件；`pluginRegistry` 遇到一个坏插件会抛错，可能让整个菜单白屏；`open_panel` 创建的窗口在 `App.tsx` 没有路由，实际会落回桌宠窗口。宿主里还注册了 noticehub、coach、ai、templates 等大量插件专属命令。所谓“纯宿主”不是加一个加载器，而是把这些命令删除或泛化，并把 AI 复盘约 8700 行 Rust/TS 代码搬出宿主。这是独立项目，不是移动目录。

清单至少要覆盖：`schemaVersion`、反向域名 `id`、`version`、`engines.pet`、`apiVersion`、`entry.ui`、`contributes`（菜单、面板、独立窗口、设置）、`permissions`、`settings` schema、可选 `sidecar`、`data.version`。版本轴要分开：宿主版本、RPC API 版本、清单 schema 版本、插件数据版本；不兼容时禁用插件并保留数据，不拖垮宿主。

### 5. 需要消解的矛盾

| 矛盾 | 处理 |
|---|---|
| 持续采集 vs 桌宠生命周期 | 已确认跟随桌宠。必须在界面写清“关闭窗口=收进托盘，退出桌宠=停止采集”，并显示采集状态、上次同步时间、启动失败原因。 |
| 两个插件各自配模型 vs 密钥碎片 | 模型选择归插件；密钥由宿主按 pluginId 命名空间用 DPAPI 保管，插件只拿到“已配置”状态，不接触明文。每个插件仍有自己的 endpoint、模型和密钥条目。 |
| 官方收录 vs 手动安装 | 官方商店只列官方插件；第三方插件通过 GitHub 或本地文件自行安装，统一走同一安装管线和校验，但标记“未验证”、不自动更新。 |
| 旧网页管理面 vs 插件 v1 范围 | 旧网页远大于看板。用户确认 v1 必须保留：平台开关与群白名单、QQ/NapCat 扫码/状态/诊断、学习通 Cookie、备份与恢复、程序更新、防火墙与网络设置、日志与重启、模型配置/推送通道/公告。日历订阅、iPhone 配对、局域网/公网地址不再保留。 |
| 无云商店 vs 目录新鲜度 | 商店目录是签名的静态 JSON，放 GitHub Release 或仓库；应用内置快照，联网时条件拉取，失败用 last-known-good；撤销列表在启动和更新前检查。没有自建服务器。 |
| 迁移 vs 回滚 | 迁移是快照加原子指针切换，不做双写；回滚是指回快照。回滚会丢切换后的新数据，必须在迁移向导里写明。 |

### 6. 推荐架构

**宿主（Rust/Tauri）**：窗口与托盘、插件管理器、包校验、沙箱 UI 宿主、版本化 RPC、sidecar 监督、按插件命名空间的密钥库、日志与支持包、商店目录客户端。宿主不选模型、不做待办/复盘业务、不读插件数据。

**插件**：清单 + 预构建前端 + 可选 sidecar。业务逻辑、数据 schema、模型选择、prompt 都在插件。插件不能直接调用 Tauri 命令，不能读别的插件数据。

**UI**：宿主提供 `plugin-window.html` 包装页，内部是 `sandbox="allow-scripts"` 的 iframe，不加 `allow-same-origin`；资源走 `plugin://<id>/...` 自定义协议，宿主校验路径不能逃出插件目录；RPC 用 postMessage，宿主绑定插件身份。待办用面板，复盘用宿主创建的独立窗口，里面仍是同一包装页。失败则用独立 webview + `plugin_rpc`，命令校验 window label 为 `plugin-<id>`。

**sidecar**：桌宠子进程，控制通道走 stdio JSON-RPC；作业对象设置 kill-on-close；先发 shutdown，宽限期后终止进程树；健康检查失败按退避重启，超过次数停止并显示日志入口；令牌经 stdin 下发，不放 argv；数据目录和日志目录由宿主分配；单实例锁。

**安装与更新**：只接受预构建产物，不在用户机器上跑构建脚本。包布局为 `plugin.json`、`ui/`、可选 `bin/`、`LICENSE`、`README.md`。安装到 staging，校验 zip 路径、清单、入口、兼容、哈希和签名，再原子切换到 `versions/<version>` 并更新 `current.json`。更新前停 sidecar、快照数据；失败自动回滚版本和数据快照。卸载默认保留数据，用户可勾选删除。

**商店**：官方收录制，只列两个官方插件；目录条目包含 id、版本、宿主范围、API 版本、下载地址、SHA-256、大小、权限、是否含本机程序、发布说明。签名用 Ed25519，应用内置公钥。上架检查清单、来源、构建产物、权限声明、干净 Windows 虚拟机上的安装/启动/崩溃/卸载、许可证和撤销演练。UI 明确写“收录不等于安全审计”。第三方插件不进入目录，用户通过两种方式手动安装：应用内粘贴 `owner/repo` 或 Release 链接，由宿主解析最新 Release 资产并下载；或自行下载 zip/tarball 后从本地文件安装。两条路径共用同一校验、权限展示和“未验证”标记，不自动更新。链接安装需要处理 GitHub API 限流、资产选择、重定向和 tag/commit 固定；本地安装作为离线兜底。

### 7. v1 范围与阶段

v1 只做两个官方插件，不做第三方 sidecar 商店、评分、搜索、依赖解析、自动更新、插件间 RPC、多平台、云同步、共享模型服务。

| 阶段 | 交付 | 成功标准 |
|---|---|---|
| P0 spike | WebView2 沙箱 iframe/自定义协议/CSP；sidecar 启停与杀进程树；旧库在线备份 dry-run | 恶意 fixture 读不到 Tauri/DOM/别的插件；宿主被杀零残留；备份校验一致 |
| P1 宿主内核 | 清单 v1、加载器、注册表容错、RPC、插件设置持久化、动态菜单/设置页 | 坏插件只禁用自身；设置重启不丢；未授权调用被拒 |
| P2 安装器 | staging、校验、原子切换、journal、回滚、降级、并发锁 | 各状态点 kill 后可恢复；装/更/滚/卸 E2E |
| P3 sidecar 监督 | 就绪、令牌、退避、日志、作业对象、孤儿回收 | 崩溃循环隔离；宿主异常退出零残留 |
| P4 待办插件 | 看板、平台开关、群白名单、NapCat 扫码/状态/诊断、学习通 Cookie、备份/恢复、插件更新入口、防火墙/网络设置、日志/重启、模型配置/推送通道/公告；迁移向导与回滚 | 真实数据副本计数/媒体/设置一致；上述管理项逐项可用；回滚恢复旧服务；重装不重复导入 |
| P5 复盘插件 | 独立窗口、只读 ZCode DB、每插件模型、发送预览、模板迁移 | fixture 可读；schema 不兼容有可操作错误；密钥不进日志/UI |
| P6 商店 | 签名目录、撤销、离线快照、手动安装门禁 | 篡改目录/包被拒；不兼容被拦；离线可用；手动包有红标 |

## Goals vs. Non-Goals

* **In-Scope Goals:**
  * 桌宠成为插件宿主，未安装插件时没有待办/复盘入口。
  * 待办与 AI 复盘是两个独立插件，各自配置模型，可独立安装、升级、卸载。
  * 官方收录制商店，只列两个官方插件，二者不预装；第三方插件不上架，用户自行从 GitHub 仓库或本地文件安装，标记为未验证。
  * 插件可携带后台组件，后台组件随桌宠启动和退出。
  * 待办插件取代群务台网页和托盘；v1 保留平台开关与群白名单、NapCat 扫码/状态/诊断、学习通 Cookie、备份/恢复、插件更新入口、防火墙/网络设置、日志/重启、模型配置/推送通道/公告；首次安装复制迁移现有本机数据，旧安装冻结可回滚。
  * 插件 UI 与宿主隔离，插件不能直接调用 Tauri 命令或读别的插件数据。

* **Out-of-Scope Non-Goals:**
  * 钉钉/微信/QQ 客户端关闭时仍持续生成待办（已取消）。
  * 群务台继续提供网页或托盘。
  * 自建云服务器、账号体系、遥测、评分、搜索、插件依赖解析。
  * v1 允许第三方 sidecar 进入官方商店。
  * 插件间 RPC、共享模型服务、双写或迁移后数据合并。
  * Windows 以外的平台。

## Alternatives Weighed

* **保持编译期静态插件，整包发版**：风险最低，但无法满足“不同的人开发、商店下载即用”，也与用户明确目标冲突。作为回退方案保留。
* **同 webview 动态加载 ESM**：复用现有 React 最省事，但没有隔离，下载插件可调用全部 Tauri 命令。拒绝。
* **每个插件起本地 HTTP UI**：开发体验标准，但重新引入端口、token 和攻击面。v1 不做；sidecar 已用 HTTP 的旧服务只作为兼容层，UI 不直连。
* **共用壳层模型服务**：省去重复配置，但与用户“各自配置”的决定冲突，且卸载语义不清。拒绝。
* **原地接管旧安装目录**：不用复制，但用户已选择复制到插件数据目录，且原地接管难以回滚。拒绝。
* **官方商店收第三方 sidecar**：生态扩展快，但无法沙箱，审查成本高。官方商店只列两个官方插件；第三方插件通过 GitHub 或本地文件手动安装，不进入目录。
* **商店从自建服务端拉取**：能动态收录，但与“不用云服务器”冲突。改为签名静态目录 + 内置快照。

## Key Decisions & Staging for Next Steps

**已确认：**

1. 群务台不再提供网页；待办以插件形式安装。
2. AI 协作复盘是独立插件，不与待办打包。
3. 每个插件各自配置模型。
4. 插件包允许携带后台组件；后台组件跟随桌宠启停。
5. 官方商店只列两个官方插件，且不预装；第三方插件不上架，用户可通过应用内 GitHub 仓库/Release 链接安装，也可从本地 zip/tarball 安装，统一标记未验证、不自动更新。
6. 首次安装复制迁移现有群务台数据；插件包不含用户数据；旧安装保留用于回滚。
7. 客户端保持打开；放弃客户端关闭仍采集。
8. AI 复盘插件携带 sidecar，复用现有 Rust 分析逻辑，随桌宠启动，打开窗口即可用。
9. 待办插件 v1 保留旧网页的管理能力：平台开关与群白名单、NapCat 扫码/状态/诊断、学习通 Cookie、备份/恢复、程序更新、防火墙/网络设置、日志/重启、模型配置/推送通道/公告；日历订阅、iPhone 配对、局域网/公网地址砍掉。
10. 模型选择归各插件；密钥由宿主按 pluginId 命名空间用 DPAPI 保管，插件不接触明文。密钥经 stdin 或环境变量注入 sidecar，不放 argv；UI 只显示“已配置”；插件数据备份默认不含密钥。
11. 迁移回滚恢复旧快照，不合并切换后的新数据；回滚前提供手动导出 JSON/CSV，迁移向导提前写明。

**评审后采纳的约束：**

1. 先做 P0 三个 spike，再决定 iframe 还是独立 webview；spike 不通过不进入插件管理器开发。
2. 官方商店只收官方 sidecar；第三方插件只通过应用内 GitHub 链接或本地文件安装，默认关闭、红色未验证、不自动更新。

**仍需用户决定的问题：**

无。剩余为 P0 的三个技术 spike 结果，不改变已确认的产品边界。

## Evidence

- `desktop-companion/src/shell/pluginTypes.ts`、`src/plugins/index.ts`、`src/panel/PanelHost.tsx`、`src/shell/shellApi.ts`、`src/pet/PetView.tsx`、`src/pet/PetSettings.tsx`
- `desktop-companion/src-tauri/src/lib.rs`、`commands.rs`、`noticehub.rs`、`coach.rs`、`coach_insights.rs`、`coach_ai.rs`、`llm.rs`、`templates.rs`
- `desktop-companion/src-tauri/tauri.conf.json`
- `notice-hub-source/packaging/launcher.py`、`noticehub/bootstrap/settings.py`、`noticehub/delivery/service.py`、`noticehub/application/source_media.py`、`noticehub/web/webapp.py`
- `desktop-companion/docs/designs/pluginization-context.md`（评审上下文）
- 研究：DeepSeek Harness 插件安装与 bundle 规范、VS Code/Obsidian/Raycast 扩展模型；见评审上下文的研究事实。
