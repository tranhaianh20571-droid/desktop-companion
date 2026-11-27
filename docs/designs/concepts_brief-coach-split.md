# AI 协作复盘拆分为独立插件

* **Author:** tranhaianh20571-droid
* **Date:** 2026-11-26
* **Status:** Brainstorm 结论，待作者裁决下节 6 项后进入 `/egm-draft`

## Overview

目标是把 AI 协作复盘（下称 coach）从桌宠宿主里整块移出，变成独立仓库的外部插件；桌宠只保留插件宿主能力，任何符合公开 v1 契约的插件都能接入。coach 现有的分析逻辑、模型调用、模板、UI 都搬到插件；插件用 Rust 侧车承载后台逻辑，用现有 React 界面做 UI，只通过 `plugin_rpc` 与声明过的 HTTP 端点工作，模型配置与 DPAPI 密钥由插件自己管，数据存插件目录，卸载只删代码不删数据。

这次改动同时要修宿主的三处结构性缺陷，否则“纯插件宿主”只是说法：商店只认一个硬编码官方包（`plugin_store.rs:14-16`、`:51-53`）；`official` 来源是 `lifecycle: pet` 常驻的唯一钥匙（`plugin_host.rs:198-213`）却没有任何哈希校验；IPC 不按插件隔离（`plugin_host.rs:546-572`、`commands.rs:124-141`）。

## Analysis

### 1. 执行顺序：不能先删宿主

coach 源码只存在于宿主，删掉后没有可复制的来源，宿主也立刻不可运行。`G:\有趣的小项目\桌宠` 不是 git 仓库，删 5,831 行无法一键回退。正确顺序：

1. 先做源码快照/tag，记录当前调试与生产 exe 哈希；
2. 修契约、补 spike，宿主产品行为不变；
3. 建独立仓库，复制并去 Tauri 化，宿主不动；
4. 宿主商店改为读目录，仍保留内置 coach；
5. 宿主删除 coach + 加入官方条目，同一次发布完成切换；
6. 契约文档、最小示例插件、验收。

把 5 放在 3 之前会出现“两个入口”的原生状态；把 5 拆成多次提交会出现不可运行的中间态。

### 2. 契约缺口：阻断级

- **同步 RPC 会卡死主线程。** `plugin_host.rs:575` 是同步命令，`plugin_sidecar.rs:290` 用 `reqwest::blocking`；`timeout_ms` 由插件声明且无上限校验（`plugin_registry.rs:129-137` 只校验 `maxBytes`），而宿主 coach 的模型超时上限是 300 秒（`llm.rs:405`）。今天 coach 不卡是因为 `ai_send` 自己 async + `spawn_blocking`（`coach_ai.rs:463-492`），搬出去这个性质就丢失。
- **侧车没起来，窗口就打不开。** `plugin_host.rs:399-401` 的 `?` 会把错误直接抛给调用方，用户看到的只是“暂时无法打开插件”。窗口与侧车启动顺序需要解耦。
- **POST 会无条件删掉顶层 `id`。** `plugin_sidecar.rs:324-329` 的 `object.remove("id")` 不看路径里有没有 `{id}`。coach 的 `ai_send(id, keep)` 依赖预览 id，搬过去会静默失败，表现为“预览过期”。
- **错误码被压成字符串。** 非 2xx 被包成 `sidecar HTTP 500: ...`（`plugin_sidecar.rs:340-343`），前端 `CoachView.tsx:31-38`、`shared.tsx:267`、`SettingsView.tsx:25` 的错误分支全部失效。
- **没有事件、没有取消、没有流式。** `plugin_host.rs:596-658` 只有 7 个方法（ping、plugin.info、window.close、window.open、sidecar.status、sidecar.health、sidecar.call），插件窗口 capability 只有 `allow-plugin-rpc`。长调用只能同步等。作者已决定补齐进度与取消，见 §10 决策 16 与 17。
- **`restart` / `singleton` 只解析不使用**（`plugin_registry.rs:111,113`），会话中途崩溃不会自愈。
- **侧车 stdout/stderr 被丢弃**（`plugin_sidecar.rs:169-170`），Rust 侧车 panic 无迹可查；文档却写“宿主捕获 stderr”。
- **健康检查响应必须是 JSON**（`plugin_sidecar.rs:87-101`、`194-221`），纯文本 `ok` 会让宿主重试后杀进程。
- **占位符只有四个**：`${port}`、`${logFile}`、`${dataDir}`、`${pluginId}`（`plugin_sidecar.rs:125-137`）。文档里的 `${logDir}` 不存在，会原样传给侧车。
- **路径参数只替换 `{id}`**，文档写 `:id` 会失效；GET 端点拿不到任何参数（`plugin_sidecar.rs:311-332`）。
- **插件窗口没有 CSP。** `plugin_host.rs:697-798` 返回插件页面时不注入任何 CSP，coach 渲染的是 ZCode 会话原文，一条带脚本的会话就是可外发全文的 XSS。
- **所有插件同源**：`http://plugin.localhost`（`plugin_host.rs:446-465`），localStorage/IndexedDB 互相可读。coach 的侧栏隐藏项、测验历史若继续放 web 存储，别的插件能读到。

### 3. 契约缺口：中低

- 菜单项没有窗口字段，点击打开“第一个声明的窗口”（`plugin_registry.rs:716-725`、`:772`）；主窗口必须排第一位才碰巧正确。
- 清单没有 `primary` 字段，coach 菜单项失去淡蓝主色（`PetView.tsx:219`）。
- 插件窗口创建没有 `.center()`（`plugin_host.rs:477-498`），宿主 coach 窗口是居中的（`commands.rs:234`）。
- `management` 是隐式保留窗口 id，会走待办专用代理分支（`plugin_host.rs:449`、`:721-760`、`:825-860`）。
- 静态资源只认 html/js/css/svg/png（`plugin_registry.rs:796-810`），woff2/webp 会以 octet-stream 返回。
- `permissions` 只解析不消费（`plugin_registry.rs:25`），安装界面无法展示真实权限。

### 4. 商店外置会削弱信任根

`source == "official"` 同时是“官方标记”和 `lifecycle: pet` 常驻自启的唯一开关（`plugin_host.rs:198-213`）。现在官方包是编译期字节；改读 exe 旁目录后，能改这个目录的人就能让任意包变成官方并随桌宠自启。现有防护是空的：`plugin_registry.rs:433` 算了 sha256、`:510-515` 写进 `current.json`，全仓没有一处拿它和期望值比对。

作者已选 ed25519 签名方案，需要落实四条：签名对象是 `catalog.json`（条目里带各 zip 的 sha256 与大小）；exe 内嵌公钥（32 字节）；私钥不进仓库、不进 zip，存在仓库外的本机路径，构建脚本从环境变量读取；私钥丢失或轮换等于发一次宿主版本换公钥，必须写进运维说明。本地 zip 手动安装仍然允许，但只能得到“未验证”标记，拿不到 `lifecycle: pet`。

同一处还有四个具体问题：

- `StoreEntry` 全是 `&'static str`（`plugin_store.rs:18-29`），无法从 JSON 反序列化，也没有 hash/size 字段。
- `plugin_id`/`version` 直接拼进文件路径（`plugin_store.rs:56`），目录改外置后必须做 id 与 semver 校验，否则 `../` 可写穿。
- 商店先 `prepare_replacement` 再校验（`plugin_store.rs:64-70`），坏包会先关掉用户已打开的插件窗口。
- 前端 `refresh` 用 `Promise.all`（`PluginStoreView.tsx:35-47`），catalog 读失败会连已安装列表一起空白；空态文案写死“安装「待办」”（`:188`）。
- 商店只比较版本相等（`PluginStoreView.tsx:270-285`），catalog 旧版本会被当成“更新”，造成降级。

`tauri.conf.json:36-38` 没有 `resources` 配置，`official/` 在 debug、便携、NSIS、MSI 四种形态下的落点未验证。

### 5. 迁移与版本

- 作者已选“用户重填一次”，因此插件**不读取**宿主的 `model.json`，也不依赖 DPAPI entropy `desktop-companion/model-key/v1`（`llm.rs:25`）。插件用自己的格式与自己的 entropy 保存密钥，宿主删掉 `llm.rs` 后两边没有共享格式。代价是升级后第一次打开复盘要重新填 endpoint、model 和 key；如果 key 只存在 DPAPI 里，用户需要去服务商重新生成。发布说明要写清这一点，并说明宿主 `model.json` 里的旧密文不会被自动删除（保留是为了宿主回滚）。
- 模板在 `app_data_dir/templates.json`（`templates.rs:44-49`），普通 JSON，按“功能搬、数据也搬”处理；本机当前不存在该文件，缺失必须当正常情况。
- 插件数据目录由宿主注入 `${dataDir}`（`plugin_host.rs:174-195`）。模板迁移要读宿主 app data 目录，建议给 `build_args` 增加通用占位符 `${hostDataDir}`，而不是让插件硬编码 `%APPDATA%\com.desktopcompanion.pet`。这是通用能力，任何插件都能用，不涉及密钥。
- **版本锚点错了**：`Cargo.toml:3` 是 `0.1.0`，产品对外 `0.9.58`；`engines.pet` 校验用的是 `CARGO_PKG_VERSION`（`plugin_registry.rs:277-284`）。把 Cargo 版本改成产品号会让所有已装插件在 `list_at` 里被静默跳过，菜单项直接消失。
- 清单没有 `data.version`（`plugin_registry.rs:16-28`），文档里却写了；插件回退到旧版读新数据没有门禁。
- `engines.api == 1` 是硬相等（`:285`）。这次若需要新增方法（事件、取消、日志），要么走 api 2，要么承认 api 1 会变。

### 6. 减法反噬

- `PetSettings.tsx:68-72` 的「模型设置…」消失后，用户不知道要装插件才有模型配置；商店空态和菜单都没有指向复盘的路径。可行解是目录条目带 `installed` 状态，未安装时在商店显示占位，菜单里不出现“复盘”字样。
- 设置浮层基线写死：`surface.rs:45`（542px）、`surface.rs:54`（行高 54）、`PetView.tsx:231-233`（`BASE_ROWS = 1`）三处联动，删掉模型设置行会留 46–54px 空洞，且 `PetView.test.tsx:254` 断言这条基线。
- 删掉 `llm.rs` 后宿主不再有任何 DPAPI 使用者，这与既有 `concepts_brief.md`「宿主按 pluginId 保管密钥」的决策相反，需要在新方案里显式作废，不能让两份文档并存。
- 28 条 Rust 测试（24 passed / 4 ignored）与 23 条前端测试随 coach 离开宿主，宿主基线从 56 变 32；不能沿用旧数字。

### 7. 搬迁范围与“功能搬、数据不搬”的区别

作者已裁决模板、侧栏隐藏项、测验历史全部随插件走，功能保留。需要写清楚一个事实：**功能搬得走，历史数据搬不走**。

- 模板在 `app_data_dir/templates.json`（`templates.rs:44-49`），普通 JSON，可以复制迁移。
- 侧栏隐藏项与测验历史在宿主 webview 的 localStorage（`hiddenEntries.ts:9`、`tabs.tsx:592`），插件窗口是另一个 origin，读不到，也无法从 Rust 侧读取。这两项的历史值仍然丢失；插件里只有功能，没有旧值。发布说明必须写明。
- 搬走后的新存储不能再放 localStorage：所有插件同源（`plugin_host.rs:446-465`），别的插件能读到。隐藏项与测验历史应存在侧车的数据目录里（例如 `settings.json`），需要新增一组 `settings.get` / `settings.set` 端点，属于插件自己的契约，不是宿主能力。

因此“全搬”的成本比字面多：模板 325 行 + 6 个命令变成侧车端点；隐藏项与测验历史要新增持久化端点与异步加载；三处都有“旧数据为空”的降级路径。活下来的是功能，不是数据。

仍然建议顺手删掉的：

- **旧插件框架死代码**：`src/plugins/**` 1,198 行、`PanelHost.tsx` 58、`pluginRegistry.ts` 67、`shellApi.ts` 39，配套 `noticehub.rs` 约 700 行。菜单已由清单驱动（`PetView.tsx:207-228`），`openPanel` 无真实调用者，`App.tsx` 没有 `window=panel` 分支。删它比拆 coach 便宜，也是“纯插件宿主”的前提。
- **3 张 wave-pattern png 全仓零引用**（`src/coach/assets/`），死资源，别搬。

### 8. 文档与治理

- `plugin-architecture.md:511-683` 的 File Impact 表写的是 `plugin_system/*`、`DC/plugins/*`、`DC/store/*`，这些路径都不存在；实际是 `plugin_registry.rs`/`plugin_host.rs`/`plugin_sidecar.rs`/`plugin_store.rs`。
- 同一文档有 12 处把复盘写成“宿主内 v1.1 插件”，`:376` 写 stdio JSON-RPC，`:616` 写 `DC/coach-sidecar/*`，全部与本次决策冲突。`:189-194` 的 `settings` schema 与代码不符且会被 serde 静默丢弃；`:231` 列的 7 个 RPC 方法一个都不存在。
- 契约文档从未创建（`:650` 规划过 `docs/plugin-api.md`）。现有文档能解释“为什么”，不能支撑“怎么写”；8 处照抄必错，其中至少 4 处静默失败。
- 命名四套并存：`resources/todo-real-<v>.zip`、`DC/store/catalog.json`、exe 旁 `official/catalog.json`、运行时临时目录 `<appdata>/store/`。
- 测试夹具占用官方命名空间（`plugin_host.rs:921` 的 `com.desktopcompanion.hello`）。
- `PROJECT_VERSIONS.md:7` 写“其余无版本号”，但宿主三处都是 `0.1.0`；拆出第二个插件后，宿主版本是两个插件的兼容锚点，台账没有这一行。
- 待办插件 `README.md:49` 教作者把 zip 放进宿主 `src-tauri/resources/` 并改 `plugin_store.rs`，与纯宿主方案直接冲突，且宿主无法单方修改。
- 文档分工缺“对外契约”这一格：建议新增 `desktop-companion/docs/plugins/`，契约与示例插件说明放这里，`docs/designs/` 继续只放内部设计。

### 9. 收益与代价（量化）

| 指标 | 现状 | 拆分后 |
| --- | --- | --- |
| 宿主 Rust | 10,320 行 | 4,489 行（−5,831） |
| 注册命令 | 40 | 24（−16，占 40%） |
| 宿主窗口 | pet / coach / settings / plugins | pet / plugins |
| 可删依赖 | — | `rusqlite`(bundled)、`regex`、`windows` 的 Security 两项 |
| Rust 测试 | 56 passed / 4 ignored | 32 passed / 0 ignored（待重跑确认） |
| 前端 | 8,072 行 | 约 5,400 行（−3,645） |
| 前端测试 | 140（静态清点 139，需 spike） | 约 117 |
| 构建步骤 | 2 | 4–5 |
| 发版耦合 | 改插件要重编宿主 | 复盘独立发版；官方目录随宿主发布 |

真正变好的是：契约被一个真实复杂插件检验（验收物应是“为复盘新增的宿主特例数 = 0”）；宿主不再编译 ZCode 私有 schema；复盘可单独出包。只是看起来变好的是：可靠性（多一个进程 + HTTP + token 链路）、测试（门禁从 56 降到 32）、构建（步骤增加）。

## Goals vs. Non-Goals

**In-Scope**

1. 宿主删除全部 coach 代码、命令、窗口路由、硬编码入口与相关资源。
2. 补齐契约：长调用不阻塞、进度与取消、结构化错误码、侧车启动与窗口解耦、stderr/日志、CSP、`{id}` 语义修正、菜单指定窗口。
3. 商店改为读 exe 旁 `official/catalog.json` + zip，catalog 用 ed25519 签名，条目带 id/version/哈希/大小校验与缺失降级。
4. coach 独立仓库：Rust 侧车 + 现有 UI + 自带构建脚本与 zip。
5. 插件首启迁移模板（只复制，失败降级为空列表）；模型配置与密钥不迁移，用户重填。
6. 契约文档 + 可安装的最小示例插件 + 宿主边界门禁测试。
7. 台账、版本、AGENTS 与设计文档同步改写。

**Out-of-Scope**

1. 自动更新、远程目录、云服务器、GitHub 链接安装。
2. 插件沙箱承诺（侧车以用户权限运行，无法限制）。
3. ZCode schema 变化的兜底（插件只读，schema 变了宿主帮不上）。
4. 侧栏隐藏项与测验历史的历史数据迁移（功能随插件保留，历史值丢失）。
5. 第三方插件上架官方商店或审核机制。
6. 插件间 UI 强隔离（同源问题只做隐私数据不入 web 存储）。

## Alternatives Weighed

| 方案 | 结论 |
| --- | --- |
| 内置复盘加“启用”开关，默认开 | 否：不满足“用户自由选择安装”，5.8k 行仍在宿主，不能单独更新。 |
| 只做契约 + 最小示例插件，暂不拆 coach | 否：动机之一就是验证契约能承载真实复杂度，示例插件测不到长调用、大响应、DPAPI、双窗口。 |
| 只搬 sidecar，UI 暂留宿主 | 否：宿主仍依赖 coach 路由与命令，减法做不干净；但可作为中间里程碑。 |
| 等出现第二个第三方插件再拆 | 否：循环依赖，动机永远无法满足。 |
| 商店继续内嵌官方包 | 否（作者已定）：复盘每发一版都要重编宿主，与独立发版相反。 |
| 侧车走 stdio JSON-RPC（旧设计） | 否：宿主得新写分帧、超时、取消、白名单；HTTP 契约已具备端点白名单与按端点超时，且 LLM 调用非流式，stdio 的长处用不上。 |
| 宿主提供通用 `secret.*` RPC | 否（作者已定）：会给第三方同样接口，等于宿主承担密钥库职责；插件自管 DPAPI。 |
| 独立仓库但共享宿主 workspace / path 依赖 | 否：两侧发布互相锁死；各自 `--locked`，重复依赖可接受。 |
| 保留内置复盘作为过渡双入口 | 否（作者已定）：卸载后入口消失是目标行为，双入口会让“是否安装”无法验证。 |
| 迁移隐藏项与测验历史的历史值 | 否：这些值在宿主 webview 的 localStorage 里，origin 不同，Rust 侧也读不到；功能随插件保留，历史值丢失，发布说明写明。 |

## Key Decisions & Staging for Next Steps

**已确认（作者）**

1. 拆分动机：其他用户可自由选择安装，并验证契约能支撑第三方插件。
2. 模型密钥插件自管，宿主不提供密钥库。
3. 侧车走现有 HTTP `sidecar.endpoints[]` 契约。
4. coach 插件开独立仓库，自带构建脚本出 zip。
5. 官方目录改为读 exe 旁 `official/catalog.json` + zip。
6. 不保留内置复盘过渡入口。
7. 侧车用 Rust 独立 exe。
8. 模板、侧栏隐藏项、测验历史随插件走，功能保留；这三项的历史数据能否迁移见 §7。

**评审后追加（作者已裁决）**

9. 顺序修正：先快照打 tag → 契约修补与 spike → 新仓库（宿主不动）→ 商店改造 → 宿主删除与切换同一次发布 → 文档验收。
10. 契约修补范围选 B：补齐进度与取消，不只修阻断项。
11. 官方信任选 A：`catalog.json` 用 ed25519 签名，exe 内嵌公钥，私钥不进仓库；本地 zip 安装仍可，但只能得到“未验证”，拿不到 `lifecycle: pet`。
12. 密钥迁移选 B：插件不读宿主 `model.json`，不共用 DPAPI entropy；升级后用户重填一次 endpoint、model 和 key。
13. 模板迁移需要读宿主 app data 目录，给 `build_args` 加通用 `${hostDataDir}` 占位符；`/health` 不依赖 ZCode 数据库与迁移结果。

**评审修正（替代早期想法）**

14. 契约修补必须做成“对任何插件都成立的性质”，不加 coach 专属分支：异步调用、结构化错误、侧车启动与窗口解耦、stderr 落日志、CSP、`{id}` 只在路径含占位符时删除、菜单可指定窗口。
15. 隐藏项与测验历史不能继续放 localStorage：所有插件同源（`plugin_host.rs:446-465`），别的插件能读到。新数据存侧车数据目录，新增插件自己的 `settings.get/set` 端点。
16. 旧插件框架死代码（`src/plugins/**` + `noticehub.rs` + panel 路径）与 3 张死资源另立一次清理，不混进这次拆分。
17. `CARGO_PKG_VERSION` 一次性改为产品版本号（现为 `0.1.0`），并同步待办插件 `engines.pet`；现在只有待办一个已装包，代价最低。改之前记录：把版本改成产品号会让不匹配的已装插件在 `list_at` 里被静默跳过（`plugin_registry.rs:560-569`），必须有安装时提示。
18. 新增宿主边界门禁：宿主 `src/`、`src-tauri/src/`、`build.rs`、`capabilities/`、`tauri.conf.json` 中 coach/复盘/模型设置关键字 0 命中，作为独立测试。

**仍待确认（2 项，进入 draft 前定）**

19. **api 版本策略**：建议保持 `api: 1` 只做加法（新增方法），把 api 2 留给破坏性变更，并把文档语义从“精确等于 1”改成“宿主支持的下限”；`plugin_registry.rs:285` 的相等校验改为范围判断。若不同意，则这次事件与取消要升 api 2，待办插件需重新打包。
20. **事件与取消的实现**：B1 宿主事件中继（约 400–700 行，插件窗口需要 `core:event` 能力，宿主按 pluginId 转发，风险是跨插件串事件）；B2 插件自建 job + 轮询（宿主零改动，侧车先返回 jobId，UI 用 `sidecar.call` 轮询 `job.status`，取消走 `job.cancel`）。建议 B2：它给的进度与取消是可用的，代价由需要长任务的插件自己承担，且不会把事件总线变成宿主的新契约面。
