# AI 协作复盘拆分为独立插件

* **Author:** tranhaianh20571-droid
* **Status:** In Review
* **Date:** 2026-11-27

--------------------------------------------------------------------------------

## Overview

把 AI 协作复盘（coach）从桌宠宿主里整块移出，做成独立仓库里的外部插件。桌宠只保留插件宿主能力：右键菜单、设置行、窗口、`plugin_rpc`、sidecar 监管、安装与商店。复盘插件由 Rust 侧车承载现有分析、模型调用和模板逻辑，UI 沿用现有 React 界面，只通过公开契约与宿主交互；模型配置和密钥由插件自己保存，数据在插件目录，卸载只删代码不删数据。

这次改动同时修宿主的三处结构性缺陷，否则“任何符合契约的插件都能接入”只是一句口号：商店只认一个硬编码官方包；`official` 来源同时是 `lifecycle: pet` 常驻自启的唯一钥匙，却没有任何完整性校验；插件 IPC 不按调用方隔离。复盘是第一个把这些缺陷全部踩到的插件，因此拆它的过程就是补契约的过程。

目标不是做一个通用应用平台。目标是让第二个官方插件可以在不修改宿主一行代码的前提下安装、运行、升级和卸载，并让第三方作者有一份能照着做出可安装 zip 的契约文档。

## The Problem

**复盘和宿主绑死，导致三件事同时做不到。**

第一，用户不能选择不装。复盘代码编在桌宠里（`src-tauri/src/coach.rs` 1,011 行、`coach_insights.rs` 2,993 行、`coach_ai.rs` 587 行、`llm.rs` 915 行、`templates.rs` 325 行；前端 `src/coach/**` 约 3,645 行），入口写死在右键菜单（`src/pet/PetView.tsx:219`）和设置浮层（`src/pet/PetSettings.tsx:68`）。只要用桌宠，就有复盘。

第二，复盘不能单独更新。改一行复盘要重新编整个宿主、重新发安装包；用户拿到的复盘版本永远等于桌宠版本。

第三，第三方没有可照做的契约。仓库里只有 722 行方案文档（`docs/designs/plugin-architecture.md`），字段、方法、生命周期多处与代码不一致；契约文档 `docs/plugin-api.md` 在设计稿里规划过（`:650`），从未创建。今天照着文档写插件，至少有 4 处会直接失败，且全部是静默失败：`settings` 写在清单根上会被丢弃、`${logDir}` 占位符不存在、健康检查返回纯文本会让宿主杀进程、后台程序 stderr 被丢进 `Stdio::null()`。

**契约本身的阻断缺陷，也要在这次一并修掉。**

- `plugin_rpc` 是同步命令（`plugin_host.rs:575`），`sidecar.call` 用 `reqwest::blocking`（`plugin_sidecar.rs:290`）；复盘现在的模型调用上限 300 秒（`llm.rs:405`），搬出去后没有 `ai_send` 那层 `spawn_blocking`，长调用会占住调用线程。
- 侧车没起来时，打开插件窗口直接返回错误（`plugin_host.rs:399-401`），用户只看到“暂时无法打开插件”。
- 非 2xx 响应被压成 `sidecar HTTP 500: ...`（`plugin_sidecar.rs:340-343`），前端按错误码分支的逻辑（`CoachView.tsx:31-38`）全部失效。
- POST 会无条件删掉顶层 `id`（`plugin_sidecar.rs:324-329`），复盘的预览态 `ai_send(id, keep)` 会静默丢失。
- 插件窗口没有 CSP（`plugin_host.rs:697-798`），而复盘渲染 ZCode 会话原文。
- 所有插件窗口同源 `http://plugin.localhost`（`plugin_host.rs:446-465`），localStorage 互相可读。

**商店的信任根也不成立。** `plugin_store.rs:13` 用 `include_bytes!` 把官方包编进 exe，`install_official_at` 只认待办一个 id（`:51-53`）。`source == "official"` 决定插件能否 `lifecycle: pet` 常驻自启（`plugin_host.rs:198-213`），而安装时算出的 sha256（`plugin_registry.rs:433`）从未与期望值比对。把官方目录改成 exe 旁的可写文件而不补校验，等于把“开机常驻”授予任何能改那个目录的人。

**为什么是现在。** 待办插件已经跑通安装、回滚、sidecar 监管和独立窗口。复盘是唯一足够复杂的第二个消费者：只读外部 SQLite、长耗时模型调用、双窗口、模板与偏好持久化、DPAPI 密钥。再等，第三方契约会先被别的插件按错误理解用坏，修起来更贵。

## Goals

1. 宿主源码（`desktop-companion/src/`、`src-tauri/src/`、`build.rs`、`capabilities/`、`tauri.conf.json`）中不出现 coach、复盘、模型设置、模板相关标识符与命令；由一条独立门禁测试保证，不靠人工检查。
2. 在只装发布产物的干净机器上，从商店安装复盘插件后右键菜单出现“AI 协作复盘”，卸载后入口消失，插件数据目录保留；两次操作都不需要重编或重启宿主之外的任何构建。
3. 一次 90 秒模型调用期间，桌宠拖动、右键菜单、设置浮层可用；调用有进度反馈，取消在 1 秒内生效，关闭窗口不留下孤儿进程。
4. 已安装的常驻插件在每次启动侧车前按文件清单校验完整性：`versions/<v>` 里任一文件被改，降级为“未验证”且不启动。
5. 每个官方包随附独立签名；商店扫描投放目录，验签通过才标为官方；本地包始终是“未验证来源”，且 `lifecycle: pet` 只由编译期 id 白名单与完整性校验共同授予。
6. 按新契约文档从零写一个最小示例插件，不改宿主源码即可安装、打开窗口、调用侧车端点、卸载。
7. 安装后侧栏全部标签页逐一可用（以现有界面为准）；卸载重装后模板、侧栏隐藏项、测验历史、模型配置与 `hasKey` 恢复。
8. 宿主单元测试基线重定并全绿；前端测试全绿；复盘插件仓库有侧车契约测试。

## Non-Goals

1. 不做自动更新、远程目录、云服务器、GitHub 链接安装；若保留签名，也不做签名之外的撤销机制。
2. 不承诺插件沙箱。侧车以当前用户权限运行，宿主无法限制它读文件、读 ZCode 库或联网；契约文档必须直说。
3. 不为 ZCode schema 变化兜底。插件只读 ZCode 库，schema 变了由插件自己处理，宿主不提供适配层。
4. 不迁移宿主旧数据：侧栏隐藏项、测验历史与模板的历史值都不迁移；三项功能随插件保留，旧值丢失，发布说明写明。
5. 不做复盘功能重构或 UI 改版。这次只搬家与适配，标签页、交互、排序、皮肤保持一致。
6. 不建立第三方插件上架流程或审核机制。
7. 不做插件间 UI 强隔离。同源问题通过“隐私数据不放 web 存储”规避，不引入每插件独立 origin。

## Open Questions

1. **签名私钥的存放与轮换**：私钥放仓库外的本机路径，构建脚本从环境变量读取。需要确认由哪台机器持有、备份方式、丢失后换公钥的发布流程；还要定开发环境是否使用独立的开发密钥对（建议：开发公钥只在 debug 构建内置，release 构建断言二进制里没有开发公钥）。没有它就无法出签名包，P3 不能开工。
2. **`official/` 在四种发布形态下的落点**：debug、便携目录、NSIS、MSI 下 `official/` 分别在哪，需要用 spike 实测；`tauri.conf.json:36-38` 目前没有 `resources` 配置。商店按候选路径依次探测，找不到时把探测过的路径写进错误。
3. **30 天 insights 的真实体积**：超过 8 MiB 就在下一版加分页；不超过则沿用单次响应。
4. **P3 是否并入 P4**：合并可少一次发布与一轮四种安装形态验证；代价是“商店改造”与“删除 coach”落在同一次不可拆的发布里，回滚面变大。并入后 P3 的“不单独发布”限制也随之消失。

--------------------------------------------------------------------------------

## Critical User Journeys (CUJs)

### CUJ 1: 新用户安装并首次使用复盘

* **Given**：桌宠已安装，未装复盘插件，`official/coach-0.1.0.zip` 与同名 `.sig` 验签通过，本机有 ZCode 会话库。
* **When**：用户右键 → 插件商店 → 在“AI 协作复盘”卡片点安装 → 在确认框看到包内清单声明的能力（含 `sidecar`）后确认 → 右键菜单出现入口 → 打开窗口 → 在模型设置窗填入 endpoint、model、key → 点测试连接 → 回到概览页。
* **Then**：安装进度可见；失败时给出原因且不关闭已开窗口；窗口打开后首屏显示本时段统计；模型测试成功提示；密钥只显示 `hasKey`，不回显明文。

### CUJ 2: 老用户升级宿主后发现复盘要装插件

* **Given**：旧宿主里有内置复盘，用户配置过模型、存过模板。
* **When**：升级到新宿主并打开右键菜单。
* **Then**：菜单里没有复盘入口，设置浮层没有“模型设置…”行；商店里复盘卡片显示“可安装”；装完后模板从空列表开始，模型配置为空并提示重新填写；侧栏隐藏项与测验历史的旧值不存在，界面用默认值且不报错。

### CUJ 3: 90 秒分析调用与取消

* **Given**：复盘插件已安装，模型已配置，选择一个 30 天范围的提问。
* **When**：点发送，然后拖动桌宠、开右键菜单、再点取消。
* **Then**：发送后立即返回任务号，界面持续显示进度；整个等待期间桌宠可拖动、菜单可打开；取消后 1 秒内状态变为已取消，不产生新请求；重开窗口后不残留半成品消息。

### CUJ 4: 官方目录被篡改

* **Given**：用户机器上的 `official/coach-0.1.0.zip` 被替换，或同名 `.sig` 不匹配。
* **When**：打开插件商店或点击安装。
* **Then**：商店显示“官方目录不可用”警告；已安装列表照常显示；本地 zip 安装仍可用但标为“未验证”；任何包都拿不到 `lifecycle: pet`。

### CUJ 5: 第三方作者照文档做出最小插件

* **Given**：作者只有 `docs/plugins/` 与 `examples/hello-plugin/`，没有宿主源码。
* **When**：改清单、写一个 30 行页面、跑 `build.py` 出 zip、在商店里本地安装。
* **Then**：安装成功并显示“未验证”；菜单出现一项；窗口能打开；页面能调用声明的三个端点并原样显示错误；卸载后入口消失、数据保留。

### CUJ 6: 卸载与重装

* **Given**：复盘插件已使用一段时间，有模板、设置、模型密钥。
* **When**：卸载插件，然后重新安装同一版本。
* **Then**：卸载后菜单与设置行消失，插件数据目录与密钥保留；重装后模板、隐藏项、模型配置与 `hasKey` 都恢复，不重复导入模板。

## Technical Plan (Architecture)

### 总体形状

```text
宿主 desktop-companion.exe
├─ pet 窗口（菜单、设置浮层）        ← 只读已装插件清单与官方目录
├─ 插件商店窗口
├─ plugin:// 静态资源 → 插件包 ui/    ← 注入 CSP；同源 plugin.localhost
├─ plugin_rpc（带会话令牌）
│   ├─ window.open / window.close
│   ├─ sidecar.status / sidecar.health / sidecar.call / sidecar.restart（按端点白名单转发）
│   └─ plugin.info / ping
├─ sidecar 监管（Job Object、stdin 令牌、health、shutdown）
└─ official/ 里的 *.zip + *.sig  ← 逐包验签通过后安装

复盘插件包 com.desktopcompanion.coach
├─ plugin.json（两个窗口、菜单、设置行、18 个端点）
├─ ui/（现有 React 界面构建产物）
└─ bin/coach-sidecar.exe（Rust，只读 ZCode 库、调模型、存模板与设置）
```

宿主与插件之间只有三类接触：清单贡献（菜单、设置行、窗口）、`plugin_rpc`、按清单声明的 HTTP 端点。宿主不认识“复盘”“模型”“模板”这些词。

### 术语与机制（读后文前先看这里）

* **侧车（sidecar）**：宿主按清单 `sidecar.command` 拉起的本机子进程。宿主负责替换启动参数里的占位符、在 stdin 写一行令牌、轮询 `health.path`、用 Job Object 保证随宿主退出、发送 `shutdown` 并给 10 秒宽限。侧车只监听 `127.0.0.1`，每个请求校验 `X-Token`。
* **两套令牌，互不复用**：一是 RPC 会话令牌，插件页面调用 `plugin_rpc` 时携带（页面侧从注入的 `__PLUGIN_TOKEN__` 读取），宿主用它绑定 pluginId；二是侧车令牌，宿主与侧车之间使用，经 stdin 下发。文档里凡说“令牌”必须能分辨是哪一种。
* **清单字段位置**：`sidecar.lifecycle` 取 `window` 或 `pet`；`sidecar.limits.maxInFlight` 声明并发上限（缺省 2）；`permissions` 是对象，当前只有 `sidecar` 与 `notifications` 两个布尔值，宿主解析但不据此限制能力；商店只展示插件名、版本与包内声明的能力，不读额外索引。`engines.pet` 是宿主版本范围，`engines.api` 是 RPC 契约版本，本期都保持 `1`。
* **四个占位符**：`${port}`、`${logFile}`、`${dataDir}`、`${pluginId}`。分别替换为可用端口、侧车日志文件、插件数据目录、插件 id。
* **页面来源**：插件资源由宿主通过 `plugin://` 协议读出，页面 origin 是 `http://plugin.localhost/<pluginId>/<windowId>/...`。宿主在文档开头注入 `__PLUGIN_WINDOW_ID__`（当前窗口 id）与 `__PLUGIN_TOKEN__`（RPC 会话令牌）。
* **安装目录**：`<appdata>/plugins/<pluginId>/versions/<version>/` 放代码，`current.json` 记当前版本、`source`（`official`/`local`）、`integrity`（`ok`/`modified`）、`zipSha256`、安装时间与文件清单，`previous.json` 记上一版同样的字段；`<appdata>/plugins/<pluginId>/data/` 放插件数据；`<appdata>/plugins/<pluginId>/logs/sidecar.log` 由侧车自己写，`logs/host-stdio.log` 由宿主捕获 stdout/stderr。卸载删 `versions/`、`logs/`、`current.json`、`previous.json`，保留 `data/`。`source` 与 `integrity` 分开记，避免“未验证”同时表示“本地来源”和“文件被改”。
* **`ensure` 与 `prepare_replacement`**：`ensure` 是宿主内部动作——窗口已存在时只聚焦，不存在时先登记“启动中”、在需要时启动侧车、再建窗口；“先启动侧车再建窗”还是反过来由实现选择，但窗口不会因侧车失败而打不开。`prepare_replacement` 在覆盖安装或卸载前停侧车、关该插件的窗口、清理会话，再动文件。
* **ZCode 库**：侧车默认读 `%USERPROFILE%\.zcode\cli\db\db.sqlite`（与宿主现有 `coach.rs` 一致），支持 `ZCODE_STORAGE_DIR` 环境变量覆盖；`--db` 可再覆盖。路径不存在时窗口打开并提示“未找到 ZCode 会话库”。
* **清单里的三处键名**：菜单与设置行分别写在 `contributes.menu` 与 `contributes.settings[]`；端点条目写在 `sidecar.endpoints[]`，每条字段为 `id`、`method`（`GET`/`POST`）、`path`、`timeoutMs`、`maxBytes`。
* **`settings.*` 端点载荷**：接受任意 JSON 对象（≤1 MiB），原样存取，不做 schema 校验；文档化的键有 `hiddenEntries`、`quizHistory`、`prefs`、`dataVersion`。`dataVersion` 由插件在每次写 `settings.json` 时维护，从 `1` 开始；读到比自身支持更高的值时拒绝启动。
* **`templates.import` 的请求形态**：`{"content":"..."}`，内容是 markdown；`content` 为空时返回 `invalid_request`。不支持从宿主旧文件导入。
* **`.sig` 的格式**：对包 zip 的原始字节签名，文件内容是小写 hex 的 64 字节签名（128 个字符），无版本头、无多签容器。每个 zip 一个同名 `.sig`。
* **`install_official_at` 与 `install_local_at` 的关系**：前者是后者的包装——先按目录条目校验 zip 大小与 sha256，再调用 `install_local_at(zip, "official")`；本地安装直接调 `install_local_at(zip, "local")`，跳过目录校验。

### 宿主侧改动（全部做成通用能力）

1. **`plugin_rpc` 改为异步执行，阻塞调用放进 `spawn_blocking`。** `sidecar.call` 的 `reqwest::blocking` 不再占住 IPC 回调线程。窗口标签与会话令牌校验不变。
2. **错误透传。** 侧车约定非 2xx 返回 `{"error": "<code>"}`；`plugin_sidecar::call` 解析出 code 后原样返回，不再拼 `sidecar HTTP 500: ...`；非 JSON 响应保留原文前 300 字。前端按 code 分支的逻辑因此可用。
3. **`{id}` 语义修正。** 只有当端点路径字符串包含 `{id}` 时，才从请求体删除顶层 `id`；路径不含占位符时原样转发。GET 端点仍然不接受参数，契约文档写明“带参一律 POST”。
4. **窗口与侧车解耦，且不留孤儿。** `plugin_open_window` 不再因侧车未就绪而失败：先建窗口并显示加载态，侧车启动失败由 `sidecar.status` 反映。侧车启动前先在状态表里登记“启动中”（`status` 返回 `starting|running|failed`），当插件已无剩余窗口且不常驻时撤销登记并终止启动；只关两个窗口中的一个不会停侧车，两个都关才停。重试按钮调用新增的 `sidecar.restart`：宿主停掉旧进程后重新 `ensure`，不依赖关窗再开；`sidecar.status` 增加 `lastError`（stderr 尾部，脱敏、限 2 KiB）与 `starting` 状态。不做自动重启；进程存活但探针挂起时由用户点重试。
5. **侧车日志落盘。** `stdout`/`stderr` 重定向到 `${logFile}`，不再 `Stdio::null()`；启动参数解析失败、panic、端口绑定失败都能在日志里看到。这是验收前提，不是可选装饰。
6. **插件页面加 CSP，从宿主策略派生。** 宿主现有策略是 `default-src 'self' ipc: http://ipc.localhost; img-src 'self' data: asset: http://asset.localhost`（`src-tauri/tauri.conf.json:32`）。插件响应头逐项列出：`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: asset: http://asset.localhost; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'`。`connect-src` 必须包含 `http://ipc.localhost`——Windows 上 `invoke` 走这个源；`ipc:` 一并保留，作为其他平台与旧行为的兜底。`default-src` 相对宿主是收窄的，这是有意的：插件页面除 `connect-src` 列出的源之外不应发起其他请求。CSP 会同时作用于插件包内的所有文档，包括管理页；因此 P1 出口要装待办 0.9.58 逐页点一遍做回归。sidecar 代理的旧网页保持原策略，避免内联脚本白屏。文档明确禁止内联脚本。
7. **菜单可指定窗口。** `contributes.menu` 增加可选 `window`；缺省仍取第一个声明的窗口，旧插件行为不变。保留该字段是为了让“菜单打开哪个窗口”成为显式契约，而不是依赖窗口声明顺序。
8. **传输层错误信封。** 超时、连接拒绝、端点不在白名单、令牌错误、侧车未运行统一返回 `{code, message, retryable}`；HTTP 非 2xx 仍先解析 `{"error": code}`。并发上限由清单声明 `sidecar.limits.maxInFlight`（缺省 2）：宿主按“该侧车在飞请求数”计数，只豁免 `health.path` 指向的探针，不识别任何业务端点名；超出时新请求返回 `BUSY`（`retryable` 为真）。新增一个 `sidecar.restart` 方法用于 UI 重试；这是加法，旧插件不受影响，`engines.api` 仍为 1。保留一版字符串兜底，避免旧插件直接崩。
9. **常驻插件启动前按文件清单校验完整性。** 安装时在现有解压循环里记录每个文件的相对路径、大小与 sha256，写成清单，随 `current.json`/`previous.json` 一起保存；启动 `lifecycle: pet` 插件前按清单逐文件比对 `versions/<v>`（不含 `data/`、`logs/`），不匹配则降级为 `integrity: modified` 且不启动。已安装但没有清单的包（待办 0.9.58）在首次启动时对 `versions/<v>` 算一次并写回。不做目录整体哈希，也不按 mtime 跳过校验——mtime 由本机进程可设，缓存会让这条控制失效。启动开销是 O(文件数)，P0 记录待办包的实测耗时；超过 1 秒目标时再引入“清单摘要未变则跳过”的缓存，而不是信任单文件时间戳。
10. **本次不做的两件事。** 不强制插件窗口居中：会顺带改变待办管理窗的打开位置，且没有目标支撑。不扩 MIME 表到 `woff2`/`webp`：当前在用的四张图全是 png，没有字体。

前九项改动只新增一个 `plugin_rpc` 方法 `sidecar.restart`，其余都是既有方法的返回值扩展与内部行为修正；`sidecar.restart` 属于加法，旧插件不受影响，`engines.api` 保持 `1` 且不需要改相等校验。`schemaVersion` 仍是 1，因为 `contributes.menu` 本来就是自由结构，新增 `window` 键不破坏旧清单。`sidecar.status` 多返回两个字段同样不是新方法。第十项不是改动，是本次明确不做的清单。

### 官方目录与商店

`official/` 是“可投放目录”：每个官方包以 `zip + sig` 成对出现，商店启动时扫描，不依赖中心索引。

```text
official/
├─ todo-0.9.58.zip
├─ todo-0.9.58.sig
├─ coach-0.1.0.zip
└─ coach-0.1.0.sig
```

* **签名对象**：zip 的原始字节。`.sig` 内容是小写 hex 的 64 字节 ed25519 签名（128 个字符）。公钥编译进 exe（32 字节）。
* **商店列表**：扫描 `*.zip`，找同名 `.sig` 验签。验签失败或缺 `.sig` 的包显示为“未验证”，仍允许本地安装，但不授予官方资格。列表只显示插件名、版本与包内声明的能力，不读额外索引文件。
* **换包不重编**：把新的 `zip` 与 `.sig` 放进 `official/`，重新打开商店即可看到新版本；不需要重编宿主。
* **`.sig` 命名**：去掉 `.zip` 后缀再加 `.sig`，即 `coach-0.1.0.zip` 对应 `coach-0.1.0.sig`；商店按这个规则精确匹配，找不到就标“未验证”。
* **密钥产生**：`scripts/generate-signing-key.mjs` 生成一对 ed25519 密钥，写出 `signing-key.json`（私钥 hex 与公钥 hex），文件放在仓库外、由 `SIGNING_KEY` 指向。公钥 hex 粘贴进 `plugin_signature.rs` 的常量。开发环境用独立的一对，公钥只在 `cfg(debug_assertions)` 下编译；release 构建必须显式提供生产公钥，构建脚本拒绝开发公钥。
* **`--check` 语义**：`sign-packages.mjs --check` 对 `official/` 每个 zip 必须存在同名 `.sig` 且验签通过；缺 sig 或缺 zip 都算失败。

校验顺序，任一步失败都不改动已安装内容、不关闭已打开窗口：

1. 读 zip 原始字节 → 用内嵌公钥验同名 `.sig`；
2. 从已验证字节解压 `plugin.json`，校验 `schemaVersion`、`engines`、`id`、semver；
3. 计算 zip 的 sha256 与大小，写进 `current.json`；
4. 逐文件解压并记录相对路径、大小、sha256，形成文件清单，随 `current.json` 保存；
5. 通过后才 `prepare_replacement` 并落盘。

`source` 与 `pet` 分开判定：

* `source`：验签通过写 `official`，本地安装写 `local`。它是来源标记，不是权限。
* `lifecycle: pet`：需要两个条件同时成立——(a) 插件 id 在 `src-tauri/official-ids.txt` 里（`include_str!` 读入；文件在门禁扫描的 `src-tauri/src/` 之外，避免与 Goal 1 的“源码零 `coach`”冲突）；(b) 启动前文件清单比对结果为 `integrity: ok`。把 `current.json` 的 `source` 改成 `official` 不会获得常驻自启。

目录缺失或签名不匹配时：商店列出能验签的包并标注问题；已安装列表与已安装插件照常运行（`pet` 的启动只按白名单与文件清单判定）；本地安装照常。`tauri.conf.json` 的 `bundle.resources` 增加 `official` 目录，debug 形态回退到 `CARGO_MANIFEST_DIR/official`。

### 复盘插件包

清单要点（完整字段在实施计划里逐项列出）：

* `id: com.desktopcompanion.coach`，版本从 `0.1.0` 起，与宿主版本解耦；
* `engines.pet: ">=0.1.0, <0.2.0"`、`engines.api: 1`。本次**不修改**宿主的 `CARGO_PKG_VERSION`（仍为 `0.1.0`），因此两个插件的兼容范围保持一致；把宿主版本改成产品号单列为后续项，因为那次改动必须同时更新两个插件清单、升插件版本、重打包重签，并让不兼容在商店可见，不能只改待办一侧。
* 两个窗口：`coach`（960×720，最小 460×500，`ui/index.html`）、`model`（560×640，`ui/model/index.html`）；
* 菜单项 `{label: "AI 协作复盘", icon: "ui/icon.svg", order: 20, window: "coach"}`；
* 设置行 `{label: "模型设置", icon: "ui/icon-model.svg", window: "model", order: 20}`；
* `permissions: {sidecar: true}`，`sidecar.lifecycle: "window"`（打开窗口时启动，全部窗口关闭后停止）。

侧车端点有两种用途：`manifest.sidecar.health.path` 指向就绪探针，宿主探测固定用 GET；同一条 `/health` 也声明在 `endpoints[]` 里（待办 0.9.58 就是这么写的），但 UI 不需要调用它。其余端点都是 POST，路径不带参数；带参数一律放请求体，不使用 `{id}` 路径替换。宿主白名单按 `endpoints[]` 执行，`{id}` 只对声明了占位符的路径生效。

| 端点 id | 方法 | 路径 | 超时 | 响应上限 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `health` | GET | `/health` | 5s | 64 KiB | 就绪探针，必须返回 JSON |
| `snapshot` | POST | `/api/snapshot` | 30s | 8 MiB | 会话快照 |
| `insights` | POST | `/api/insights` | 60s | 16 MiB | 统计分析 |
| `ai.prepare` | POST | `/api/ai/prepare` | 10s | 2 MiB | 生成预览与脱敏 |
| `ai.send` | POST | `/api/ai/send` | 10s | 64 KiB | 只建任务，立即返回 `jobId` |
| `job.status` | POST | `/api/jobs/status` | 10s | 4 KiB | 阶段、已用时间、进度、错误 |
| `job.result` | POST | `/api/jobs/result` | 30s | 16 MiB | 一次性取结果 |
| `job.cancel` | POST | `/api/jobs/cancel` | 10s | 64 KiB | 取消任务 |
| `templates.list` | POST | `/api/templates/list` | 10s | 2 MiB | 模板列表 |
| `templates.save` | POST | `/api/templates/save` | 10s | 64 KiB | 新建或覆盖 |
| `templates.delete` | POST | `/api/templates/delete` | 10s | 64 KiB | 删除 |
| `templates.export` | POST | `/api/templates/export` | 10s | 4 MiB | 导出 markdown |
| `templates.import` | POST | `/api/templates/import` | 10s | 4 MiB | 导入 markdown |
| `settings.get` | POST | `/api/settings/get` | 10s | 1 MiB | 隐藏项、测验历史、偏好 |
| `settings.set` | POST | `/api/settings/set` | 10s | 64 KiB | 写回 |
| `model.get` | POST | `/api/model/get` | 10s | 64 KiB | 模型配置与 `hasKey` |
| `model.save` | POST | `/api/model/save` | 10s | 64 KiB | 保存，密钥进 DPAPI |
| `model.test` | POST | `/api/model/test` | 120s | 64 KiB | 测试连接 |

错误码（宿主与侧车共用，`retryable` 为 UI 是否可自动退避重试）：

| code | 触发 | retryable |
| --- | --- | --- |
| `timeout` | 端点或模型调用超时 | 是 |
| `refused` | 侧车端口拒绝连接 | 是 |
| `endpoint_not_allowed` | 请求不在 `endpoints[]` | 否 |
| `token_invalid` | `X-Token` 或会话令牌不匹配 | 否 |
| `busy` | 超过 `sidecar.limits.maxInFlight` | 是 |
| `job_unknown` | 任务 id 不存在或已结束 | 否 |
| `invalid_request` | 请求体缺字段或超限 | 否 |
| `database_missing` / `database_busy` / `database_incompatible` | ZCode 库不存在、被占用、schema 不符 | 前两个是 |
| `model_not_configured` | 插件没有保存模型配置 | 否 |
| `upstream_error` | 模型服务返回非 2xx | 是 |
| `cancelled` | 用户取消 | 否 |

任务阶段枚举：`queued`、`preparing`、`requesting`、`receiving`、`done`、`failed`、`cancelled`。`job.status` 的 `stage` 只取这些值，UI 文案按此映射。

长任务的进度与取消由侧车自己实现：`ai.send` 返回 `jobId` 后，侧车在后台执行模型调用，把阶段、已用时间、进度写进内存任务表；UI 每 500 毫秒调 `job.status`（响应必须小于 4 KiB），完成后调一次 `job.result` 取结果，取消调 `job.cancel`。任务表只放内存，不落盘：侧车随窗口生命周期停止，落盘也不能续跑，反而会把会话派生的分析文本写进磁盘。

窗口重开后不恢复进行中的任务：任务表只放内存，关掉全部插件窗口就会停止侧车，正在执行的模型调用随之中断。UI 在发送前显示一句静态提示“关闭窗口后分析会中断”；不保存任务指针，也不做“上次分析已中断”的恢复流程。`job.status` 对未知 id 返回 `job.unknown`，只用于防御过期消息。宿主不新增事件方法；若以后确需推送，可在同一任务模型上加宿主事件中继，不改变侧车协议。

取消的实现方式固定为异步 HTTP：模型调用返回 future，取消时丢弃 future 并关闭连接，不用“只置标志、线程继续跑”的阻塞实现。并发与 `BUSY` 的规则见宿主改动第 9 项；单次模型调用上限 300 秒，超时由侧车记为 `timeout` 终态，UI 显示可重试。

取消的要求见上：异步丢弃 future，1 秒内关闭到模型服务的连接并释放执行资源；不接受“只置标志、线程继续跑”的实现。

数据目录布局（`${dataDir}` 由宿主注入）：

```text
data/
├─ model.json         endpoint、model、DPAPI blob（插件自己的 entropy）
├─ settings.json      hiddenEntries、quizHistory、prefs、dataVersion
└─ templates.json     模板列表
```

侧车只写 `${logFile}` 一处日志，不再另建副本；保留与脱敏规则只有一套。

### 旧数据

宿主旧模板不迁移。宿主的 `templates.json` 留在原处，插件的模板列表从空开始；发布说明写明旧模板不会自动导入。需要保留的用户先用现有 markdown 导出，再在插件里用 `templates.import` 导入。不读取宿主 `model.json`，不依赖宿主 DPAPI entropy。

### 安装、升级、卸载与刷新

* **安装**：商店条目或本地 zip 走同一条 `install_local_at` 路径。先解压到 `versions/.staging-<pid>-<seq>/`，在同一个文件句柄内完成大小、sha256 与包内清单校验，再写临时 `current.json` 并原子替换；切换前不删活动版本，失败只清理 staging。
* **升级**：仅当目录版本 **semver 高于**已装版本时显示“更新”；低于时显示“已安装更高版本”，不允许降级安装。成功后旧版本保留为 `previous`，失败则当前版本不变。
* **回滚**：`plugin_rollback` 切回 `previous`；`data/` 不动；`settings.json` 的 `dataVersion` 高于插件支持的版本时，插件拒绝启动并提示，不尝试读新数据。
* **卸载**：`plugin_uninstall` 先 `prepare_replacement`（停侧车、关窗、清会话），再删 `versions/` 与 `current.json`/`previous.json`，保留 `data/`。卸载入口在插件商店的已安装列表里。
* **刷新**：本期不做事件推送。pet 窗口在每次打开右键菜单和设置浮层时重新调用宿主命令 `plugin_list`（这是 Tauri 命令，不在 `plugin_rpc` 方法表里）；商店窗口在安装、卸载、回滚成功后本地刷新。因此“装完立刻能看到入口”的准确含义是“下一次打开菜单时可见”，不需要重启宿主。

### 契约文档与示例插件

* `desktop-companion/docs/plugins/README.md`：索引与阅读顺序；
* `manifest.md`：字段、默认值、校验规则、保留窗口 id `management`、`permissions` 当前不生效的说明；
* `rpc.md`：8 个方法（含 `sidecar.restart`）、令牌来源、错误码、调用时序（安装 → 打开窗口 → 侧车就绪）；
* `sidecar.md`：启动参数与四个占位符、`.py` 与 exe 两类包的启动规则与前置依赖、stdin 令牌、`/health` 必须是 JSON 且用 GET、端点白名单、超时与上限、优雅退出、日志位置、长任务与并发要求；
* `packaging.md`：zip 布局、体积与条目上限、图标规则、版本一致要求、`official/` 与签名流程；
* `security.md`：侧车以用户权限运行、同源存储、CSP、密钥归属；
* `examples/hello-plugin/`（仓库根下）：可安装的最小插件，包含两个窗口、菜单、设置行、一个 Python 侧车与三条端点，附 `EXPECTED.md` 说明安装后应看到什么；契约文档从 `docs/plugins/` 指向这里。

### 顺序与发布边界

| 阶段 | 内容 | 可发布 |
| --- | --- | --- |
| P0 | 源码快照打 tag；六项 spike（`official/` 落点、Rust 侧车冷启动与 `/health` 耗时、30 天 insights 真实体积、同步 RPC 的实际阻塞范围、完整性校验的启动耗时、16 MiB 响应的 webview 峰值内存） | 不发布 |
| P1 | 宿主九项通用能力 + 测试；`examples/hello-plugin/` 在 P1 出口可用，用来验证契约；内置复盘仍在，行为不变 | 可发布，用户无感 |
| P2 | 复盘独立仓库：侧车、UI 适配、清单、构建脚本、契约测试；用本地 zip 在现宿主上验证 | 不发布 |
| P3 | 商店改造：目录、签名、校验、降级、前端；只放待办条目 | 不单独发布；签名密钥归属未定前不得称“可发布” |
| P4 | 宿主删除 coach/llm/templates、路由、入口、资源；`official/` 加入复盘条目；边界门禁上线 | 本阶段即发布，删除与加条目不可拆 |
| P5 | 契约文档、台账与版本更新、干净机器验收 | 随 P4 文档发布 |

P4 是唯一不可拆的发布：删除宿主代码与加入官方条目必须同一次完成，否则要么出现两个入口，要么没有任何复盘入口。P4 开工前必须先落实 Open Questions 第 1 项（私钥归属与签名机器），否则打不出签名包。P4 出口还要装待办 0.9.58 逐页点一遍，确认新 CSP 没有打断在产插件。

## Alternatives Considered

### Alternative A: 内置复盘加“启用”开关，默认开

* **Pros**：1–2 天可完成；用户可以不看复盘；宿主行为其余不变。
* **Cons**：5.8k 行 Rust 与 3.6k 行前端仍在宿主，发版仍绑定；第三方契约完全没有被验证；卸载语义不存在。
* **Reason for Rejection**：Rejected by author：不满足“其他用户可以自由选择是否安装”，也不能验证契约能承载第三方插件。

### Alternative B: 只做契约与最小示例插件，暂不拆复盘

* **Pros**：改动面小；契约缺口能先补齐；宿主产品行为不变。
* **Cons**：示例插件测不到只读外部 SQLite、300 秒模型调用、双窗口、DPAPI 密钥、大响应这五类真实压力；复盘仍然和宿主同发版。
* **Reason for Rejection**：Rejected by author：拆复盘的动机之一就是让契约接受真实复杂度的检验，示例插件证明不了这一点。

### Alternative C: 只搬侧车，UI 暂留宿主

* **Pros**：先解决分析逻辑与模型调用；UI 仍用宿主窗口，改动少；可当作中间里程碑。
* **Cons**：宿主仍保留 coach 路由、`coachApi`/`modelApi`、模型设置行与两条窗口路由，减法做不干净；UI 与侧车跨进程边界仍然特殊。
* **Reason for Rejection**：Rejected by author：宿主删除不完整，“入口只来自插件”无法验证；只作为阶段划分的参考。

### Alternative D: 等出现第二个第三方插件再拆

* **Pros**：不需要预付契约与拆仓库的成本；由真实需求驱动。
* **Cons**：第一个第三方插件出现时，契约仍是错的，拆复盘的动机会被推迟到无限期；循环依赖。
* **Reason for Rejection**：Rejected by author：等不到第一个第三方，因为契约不成立；复盘就是那个“第一个第三方”。

### Alternative E: 商店继续内嵌官方包

* **Pros**：完整性由编译期字节保证，不需要签名；商店永远可用；实现零改动。
* **Cons**：每加或升一个官方插件都要重编宿主、重发安装包；`plugin_store.rs` 要再加一组常量与 `include_bytes!`。
* **Reason for Rejection**：Rejected by author：复盘独立发版的核心诉求与内嵌直接冲突；省下的只是几个常量。

### Alternative F: 官方目录外置，但只靠编译期 id + sha256 白名单

* **Pros**：完整性等价于内嵌；无密钥管理；目录被替换会因哈希不匹配被拒。
* **Cons**：每次发版仍要改宿主源码并重编，只是省了二进制体积；白名单与目录两处版本需要人工同步；换包不重编的诉求没有实现。
* **Reason for Rejection**：Rejected by author：外置的目的就是不再重编；包级签名能同时满足外置与完整性。白名单保留为 `lifecycle: pet` 的授权判据，不再承担来源判定。

### Alternative G: 取消 `official` 的 `lifecycle: pet` 特权，官方只留标签

* **Pros**：代码最少；彻底消除“能写目录就能自启”的风险；所有插件同等对待。
* **Cons**：待办现在靠 `lifecycle: pet` 在桌宠启动时拉起采集器，取消后采集只在打开弹层时工作，功能回归；`official` 失去任何实际意义。
* **Reason for Rejection**：Rejected by author：会打断待办采集；官方与常驻的关系改由签名目录约束更合适。

### Alternative H: 侧车走 stdio JSON-RPC

* **Pros**：无端口、无令牌暴露；私有管道；理论上更小的攻击面。
* **Cons**：宿主需要新写分帧、请求 id、超时、取消、大小上限、stderr 分流与白名单；与待办插件形成两套契约；调试只能手喂 JSON。
* **Reason for Rejection**：Rejected by author：现有 HTTP 契约已有端点白名单与按端点超时，模型调用非流式，stdio 的长处用不上；两套契约会拖累第三方文档。

### Alternative I: 宿主提供通用 `secret.get/set` RPC

* **Pros**：插件不必各自实现 DPAPI；密钥统一按 pluginId 隔离；安装界面可统一展示。
* **Cons**：宿主承担密钥库职责，第三方插件都能读写自己的密钥，宿主成为安全边界；与“宿主只做原生能力”的边界冲突；需要权限模型配套。
* **Reason for Rejection**：Rejected by author：密钥由插件自管，宿主不提供密钥库；代价是每个需要密钥的插件自己实现保护。

### Alternative J: 迁移密钥时复制宿主 DPAPI blob

* **Pros**：用户零操作，endpoint、模型、密钥全保留；实现约 10–30 行，因为同用户同 entropy 可直接复用密文；宿主回滚后旧配置仍可用。
* **Cons**：插件永久知道宿主的路径、字段名、base64、entropy、DPAPI flags 五处格式；宿主改格式即静默失败；宿主 `model.json` 里的密文永久保留，卸载插件后仍在。
* **Reason for Rejection**：Rejected by author：宁可让用户重填一次，也不让插件承担宿主内部格式的永久耦合。

### Alternative K: 独立仓库但共享宿主 workspace 或 path 依赖

* **Pros**：依赖版本只有一份；类型与工具函数可直接复用；编译一次即可。
* **Cons**：两侧发布互相锁死；宿主改一个公共类型会要求插件同步发版；插件仓库不能独立 `--locked` 构建。
* **Reason for Rejection**：Rejected by author：两侧各自 `Cargo.lock`，重复依赖可以接受，发布独立性更重要。

### Alternative L: 保留内置复盘作为过渡双入口

* **Pros**：升级不打断使用；插件出问题还能回退到内置入口；用户迁移压力小。
* **Cons**：两个入口同时存在时，“是否安装插件”无法验证；模型配置与密钥出现两套；用户会继续用内置入口，插件永远测不到真实使用。
* **Reason for Rejection**：Rejected by author：入口只来自插件是本次要验证的核心行为，过渡双入口会让验收失效。

### Alternative M: 迁移侧栏隐藏项与测验历史的历史值

* **Pros**：用户习惯完全延续；不用解释“为什么我的隐藏设置没了”。
* **Cons**：值在宿主 webview 的 localStorage，插件窗口 origin 不同读不到，Rust 侧也读不到；只能在宿主保留一段一次性读取并转发的代码，为一个即将删除的 UI 偏好新增对外通道。
* **Reason for Rejection**：Rejected by author：功能随插件保留，历史值丢失并在发布说明写明；不为此新增宿主特例。

### Alternative N: 长任务由宿主事件中继推送

* **Pros**：UI 不用轮询；进度与结果可实时推送；以后通知类能力可复用同一通道。
* **Cons**：插件窗口需要 `core:event` 能力；宿主必须按 pluginId 转发并防止跨插件串事件；约 400–700 行新代码与新契约面；测试要覆盖订阅泄漏与事件错投。
* **Reason for Rejection**：Rejected by author：侧车自建任务表加轮询已能给进度与取消，宿主零改动；推送留作可选增强，不阻塞本次拆分。

### Alternative O: 删除模板、隐藏项、测验历史，不搬

* **Pros**：少搬约 1.2k 行、少 5 个侧车端点；技术债不搬家。
* **Cons**：侧栏 9 个标签页没有搜索，隐藏项是当前唯一降噪手段，直接删会让界面更乱；模板库虽然内容从不被模型消费，但仍是“存常用句子再复制”的工具。
* **Reason for Rejection**：Rejected by author：功能保留，数据存放改到侧车目录；用“隐私数据不进共享 localStorage”解决同源问题。

--------------------------------------------------------------------------------

## Risks & Mitigations

| 失败模式 | 缓解 | 验证 |
| --- | --- | --- |
| 官方包在 `official/` 里被替换或篡改 | 每个 zip 随附 `.sig`，安装前用内嵌公钥验签 | 篡改 zip 一个字节后安装被拒 |
| 安装后的文件被改 | 安装时生成逐文件清单；`lifecycle: pet` 启动前比对，`integrity` 变 `modified` 则不启动。`window` 生命周期不比对，只靠安装时验签 | 改 `versions/<v>` 任一文件后重启常驻插件 |
| 改 `current.json` 的 `source` 骗过常驻授权 | `pet` 只认编译期 id 白名单加完整性，不认 `source` | 手改 `source` 后 `pet` 仍不启动 |
| 侧车启动失败或探针挂起 | 窗口先开并显示加载态；`sidecar.status` 带 `lastError`；`sidecar.restart` 手动重试 | 改坏启动参数、挂起探针各测一次 |
| 侧车反复崩溃 | 不做自动重启；`lastError` 只用于显示，重试由用户触发 | 连续杀进程 10 次，无进程泄漏 |
| 长模型调用阻塞 UI | 宿主 `plugin_rpc` 异步；`ai.send` 只建任务，UI 轮询 4 KiB 状态 | 90 秒调用期间拖动/右键/设置 |
| 关窗中断分析 | 发送前显示静态提示“关闭窗口后分析会中断”；不保存任务指针，重开不假装恢复 | 任务中关窗再开，只显示提示 |
| 官方目录缺失或损坏 | 商店标注问题，已安装列表与已装插件照常，本地安装照常 | 删除目录、改坏 JSON |
| 安装过程失败或断电 | staging 目录 + 指针原子替换，切换前不删活动版本（`plugin_registry.rs`） | 断点模拟 |
| 目录里出现更低版本被当成更新 | semver 比较，已装更高时显示“已安装更高版本”（`plugin_store.rs`、`PluginStoreView.tsx`） | 版本比较用例 |
| 校验与安装之间包被替换（TOCTOU） | 同一文件句柄内完成校验与解压（`plugin_store.rs`） | 并发替换测试 |
| 日志无限增长 | 单文件上限 4 MiB，超过后轮转为 `.1`（`plugin_sidecar.rs`） | 长跑日志体积检查 |
| 杀软误杀侧车 exe | 检测文件缺失，商店提供“修复/重新安装”（`PluginStoreView.tsx`） | 删除 exe 后重装 |

以上五项都在 P3/P4 文件表里有对应行；没有落点的条目不得留在本表。

## Non-Functional Requirements

### 安全与隐私

* 官方包来源由每个包各自的 ed25519 签名保证；完整由安装时的文件清单与启动时的比对保证；本地包标记为“未验证来源”，且 `lifecycle: pet` 只由编译期 id 白名单加完整性校验授予。
* 侧车令牌只经 stdin 下发，只在 `127.0.0.1` 监听，每个请求校验 `X-Token`。
* 密钥用插件自己的 DPAPI entropy 保存；日志与预览沿用现有脱敏规则（`coach_insights::mask_secrets`）。
* 插件页面有 CSP，不允许外连；隐私数据（隐藏项、测验历史）存侧车数据目录，不放共享 localStorage。
* 同源问题不在本次修复范围，契约文档必须写明“不要把敏感数据放 localStorage”。

### 性能

* 侧车从 spawn 到 `/health` 200 目标 1 秒内。宿主单次探测 700 ms 超时加 100 ms 间隔、最多 50 次尝试（`plugin_sidecar.rs:194-221`），最坏约 40 秒；因此窗口必须先开并显示加载态，用户不会面对一段空白等待。这是代码推导值，P0 用真实待办包复测并记录。
* 90 秒模型调用期间，桌宠交互不阻塞；`job.status` 轮询间隔 500 毫秒且响应小于 4 KiB，结果走 `job.result` 一次取回；取消 1 秒内生效并释放连接与线程。
* 单次响应默认上限 1 MiB；具体以每个端点在清单里的声明为准（`snapshot` 8 MiB、`insights`/`job.result` 16 MiB、`templates.export`/`import` 4 MiB）。宿主按声明执行，侧车也按同一张表自检；超过声明上限一律整体失败，不静默截断。30 天 insights 真实体积由 P0 spike 测量：若超过 8 MiB，在下一版加分页，不阻塞本次。
* `insights` 必须在 SQL 侧聚合，只把汇总与裁剪后的证据片段放进响应。P0 实测本机 30 天的 `part` 原始文本约 580 MiB、17 万行；把明细全量读进内存会撑爆侧车，也会让响应远超上限。
* 16 MiB 的 JSON 仍是一次性穿过 IPC 进入 webview，峰值内存约为响应大小的数倍。P0 记录宿主 webview 进程的峰值 RSS；超过响应大小 3 倍就在下一版改为 `job.result` 带 `offset` 分块取回。

### 兼容与回滚

* `schemaVersion: 1`、`engines.api: 1` 不变；新增能力全部是加法，旧插件不受影响。
* 插件回滚只切 `versions/<v>` 与 `current.json`；`settings.json` 带 `dataVersion`，旧代码读到更高版本时拒绝启动并提示。
* 宿主回滚到旧版时，旧 `model.json`/`templates.json` 未被修改，内置复盘可用；插件安装目录与新数据目录互不影响。

### 发布物

* 发布目录必须同时包含 `desktop-companion.exe` 与 `official/`；单发 exe 会导致商店为空。
* 签名私钥不进仓库、不进 zip、不进发布物；丢失需发版换公钥。

--------------------------------------------------------------------------------

## Additional Resources

* `docs/designs/concepts_brief-coach-split.md`：本次 brainstorm 的决策与评审结论。
* `docs/designs/plugin-architecture.md`：插件系统原始方案，含 v1 范围决策、评审阻断项与文件影响表。
* `docs/designs/pluginization-context.md`：插件化评审的只读上下文与既有代码事实。
* `AGENTS.md`（工作区根）：构建命令、目录约定、已知坑与数据安全规则。
* `G:\有趣的小项目\desktop-companion-todo-plugin\`：现存唯一外部插件实例，`plugin.json`、`build.py`、`ui/todo.js` 是契约的现实参照。
* `spikes/P4A-REAL-3-REPORT.md`：真实迁移与采集证据，按路径引用 `resources/todo-real-0.8.0.zip`，因此该包不能删。

## Future Improvements

* **推送式进度**：在同一任务模型上加宿主事件中继，把轮询换成推送，不改变侧车协议。
* **目录远程刷新与撤销**：签名目录已为远程分发留好结构，但本次不做网络拉取。
* **第三方签名与审核**：同一验签机制可扩展到第三方作者，需要配套的信任展示。
* **插件间独立 origin**：彻底解决同源 localStorage 互读，代价是每插件一个协议或子域。
* **自动更新**：依赖签名与版本比较，本次只做手动安装与商店安装。
* **隐藏项自动降噪**：用“只显示本时段有活动的项目”替代手工隐藏，减少一个持久化面。
* **ZCode schema 适配层**：若 ZCode 库结构变化，可在侧车里做版本识别与降级，而不是让插件静默失效。

--------------------------------------------------------------------------------

## Detailed Implementation Plan

### P0 快照与 spike

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `desktop-companion/nh-tmp/coach-split-spikes.md` | Create | 记录六项 spike 的命令、观察值、阈值判定与结论；不写代码。 |
| 工作区 | 初始化 git 并打 tag `pre-coach-split`；记录三个 exe 的 sha256（`target/debug/desktop-companion.exe`、`成果/桌宠/desktop-companion-coach-ai.exe`、当前生产包） | 当前不是 git 仓库。删除量是 5,831 行 Rust 加 `src/coach/**` 6,723 行与 7 张 PNG，共约 12.5k 行，无法回退。哈希写进上面的 spike 文件。 |

六项 spike 与阈值：`official/` 在 debug/便携/NSIS/MSI 的落点（四种形态都能被商店找到才算过）；去 Tauri 后侧车体积、CRT、冷启动与 `/health` 耗时（冷启动 <1s、静态 CRT 链接通过）；30 天 insights 响应体积（>8 MiB 则下一版分页，>16 MiB 则本次就分页）；同步 `plugin_rpc` 的阻塞范围（必须能在 90 秒调用期间拖动桌宠）；常驻插件文件清单比对耗时（>1s 则启用“清单摘要未变跳过”缓存）；16 MiB 响应进入 webview 的峰值内存（>48 MiB 则本次改分块）。任一项不达标，对应设计点按括号里的分支改，不进入 P3。

### P1 宿主通用能力（内置复盘仍在）

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `src-tauri/src/plugin_host.rs` | Modify | `plugin_rpc` 改异步，阻塞转发放 `spawn_blocking`；新增 `sidecar.restart` 方法；`plugin_open_window` 先建窗口、侧车失败不阻断，启动前登记“启动中”并在窗口销毁时撤销；菜单贡献解析 `window` 字段（存在时覆盖 `defaultWindow`，缺省仍取第一个窗口）；静态资源响应注入从宿主策略派生的 CSP（含 `ipc:`）。 |
| `src-tauri/src/plugin_sidecar.rs` | Modify | 非 2xx 解析 `{"error": code}` 并原样返回；传输层失败统一为 `{code, message, retryable}`；仅路径含 `{id}` 时从 body 删 `id`；`stdout`/`stderr` 重定向到宿主单独文件 `<plugin>/logs/host-stdio.log`（不与侧车自己的 `${logFile}` 共用），单文件超过 4 MiB 轮转为 `.1`；`status` 返回 `lastError`（每插件保留最近一次启动失败原因）与 `starting`；按清单 `sidecar.limits.maxInFlight` 计数，只豁免 health 探针。 |
| `src-tauri/src/plugin_registry.rs` | Modify | 菜单贡献结构体化并校验 `window` 指向已声明窗口；清单解析新增 `sidecar.limits.maxInFlight`（缺省 2，允许 1–8，越界按清单错误拒绝安装）；`PluginView` 增加 `compatible`/`reason`，不兼容插件不再静默消失也不再出现在菜单；`valid_id` 提升为 `pub(crate)` 供商店复用。 |
| `examples/hello-plugin/plugin.json`、`ui/index.html`、`ui/second/index.html`、`ui/main.js`、`ui/style.css`、`ui/icon.svg`、`bin/sidecar.py`、`README.md`、`EXPECTED.md`、`build.py` | Create | 最小示例插件，id 与调试钩子一致为 `com.desktopcompanion.hello`；两窗口、菜单、设置行、三条端点，`ui/main.js` 调全 8 个 RPC 方法并原样显示错误；Python 侧车用 `ThreadingHTTPServer`，示范长任务期间 `/health` 与取消仍可响应。 |
| `src-tauri/src/plugin_host.rs` 测试 | Modify | 新增：菜单 `window` 覆盖与缺省、CSP 头含 `http://ipc.localhost`、`{id}` 两种路径、错误信封透传、启动中占位与销毁撤销、`sidecar.restart` 成功与失败。 |
| `src-tauri/src/plugin_sidecar.rs` 测试 | Modify | 该文件目前没有测试；新增最小 HTTP 夹具，覆盖令牌校验、错误信封、超时、`host-stdio.log` 轮转、`${dataDir}` 替换、`maxInFlight` 计数与 `BUSY`。 |
| `scripts/check-host-boundary.mjs` | Create | 宿主边界门禁；`scripts/` 目录在 P1 同时创建。门禁自身与 `host_has_no_coach_commands` 测试里的关键字用拼接字符串构造（如 `'coa' + 'ch'`），避免门禁扫到自己。P1 只提供脚本与 `--report` 模式；此时宿主仍有复盘代码，严格模式要到 P4 才会通过。 |
| `package.json` | Modify | 增加 `check:boundary`（严格）与 `check:boundary:report`（只报告）两个脚本；P1 不并入 `npm test`，P4 再把严格模式接到测试前置。 |
| `src-tauri/capabilities/plugins.json` | 不改 | 不新增 capability 项；新增的 `sidecar.restart` 仍在 `allow-plugin-rpc` 覆盖内，插件窗口权限不变。 |

P1 不触碰 coach 模块；内置复盘继续走宿主命令，行为不变。

### P2 复盘插件仓库（宿主不动）

新仓库 `G:\有趣的小项目\desktop-companion-coach-plugin\`，与待办插件平级。

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `Cargo.toml` | Create | workspace 定义两个 crate；工具链版本与宿主 `rust-toolchain.toml` 相同（宿主没有时用 `rustc --version` 记录到 README）；提交 `Cargo.lock`。 |
| `rust-toolchain.toml` | Create | 固定上面的版本，避免与宿主构建漂移。 |
| `crates/coach-core/Cargo.toml` | Create | 依赖 rusqlite(bundled)、regex、serde、chrono、reqwest(async + rustls-tls)、sha2、windows(Security/Cryptography)；不依赖 tauri。 |
| `crates/coach-core/src/db.rs` | Create | 从 `coach.rs` 搬迁只读打开、schema 校验、快照查询；删除窗口标签守卫，DB 路径改为参数。 |
| `crates/coach-core/src/insights.rs` | Create | 从 `coach_insights.rs` 搬迁统计与脱敏；删除窗口守卫；输出结构不变。 |
| `crates/coach-core/src/llm.rs` | Create | 把宿主 `llm.rs` 的阻塞客户端**改写为 async reqwest**（保留 URL 归一化、错误分类、脱敏规则）；配置来源改为插件自己的 `model.json`。 |
| `crates/coach-core/src/dpapi.rs` | Create | 用 `windows` crate 的 `CryptProtectData`/`CryptUnprotectData` 实现 protect/unprotect，entropy 为插件常量；不复用宿主源码，不引入 `dpapi` crate。 |
| `crates/coach-core/src/ai.rs` | Create | 从 `coach_ai.rs` 搬迁预览、脱敏、发送；改为任务模型，暴露 `prepare/send/status/cancel`。 |
| `crates/coach-core/src/templates.rs` | Create | 从 `templates.rs` 搬迁存储与导入导出；路径改参数；删除窗口守卫。 |
| `crates/coach-core/src/settings.rs` | Create | 新文件：`settings.json` 读写（隐藏项、测验历史、偏好、`dataVersion`）。 |
| `crates/coach-core/src/lib.rs` | Create | 模块导出与错误类型。 |
| `crates/coach-sidecar/Cargo.toml` | Create | 依赖 `coach-core`、`tokio`、`axum`；release 用静态 CRT。 |
| `crates/coach-sidecar/src/main.rs` | Create | 解析 `--port`（必填）`--data-dir`（必填）`--log-file`（必填）`--db`（可选，缺省 `%USERPROFILE%\.zcode\db.sqlite`）；启动前读 stdin 一行令牌；初始化日志与 panic hook；绑定 `127.0.0.1`；收到 stdin 的 `shutdown` 行后优雅退出。 |
| `crates/coach-sidecar/src/http.rs` | Create | 18 个端点路由与统一错误信封；每请求校验 `X-Token`；请求体上限 4 MiB；`/health` 用 GET，其余 POST；错误码与任务阶段按 Technical Plan 的两张表实现。 |
| `crates/coach-sidecar/src/jobs.rs` | Create | 内存任务表、状态机（`queued → preparing → requesting → receiving → done | failed | cancelled`）、进度、结果与取消；不落盘；单次模型调用上限 300 秒。 |
| `crates/coach-sidecar/src/logging.rs` | Create | 文件日志、脱敏、panic 捕获。 |
| `crates/coach-core/tests/fixture.rs` | Create | fixture SQLite 的快照、统计、数据库缺失/损坏用例；建表语句从 `coach.rs:569` 与 `coach_insights.rs:2641` 的测试夹具搬。 |
| `crates/coach-sidecar/tests/http.rs` | Create | 令牌、错误码、超时、取消、并发、模板空列表。 |
| `ui/package.json`、`ui/package-lock.json`、`ui/vite.config.ts`、`ui/tsconfig.json` | Create | 独立前端工程；`base: './'`；按 `__PLUGIN_WINDOW_ID__` 决定渲染 coach 还是 model；`scripts.test` = `vitest run`，devDependencies 含 vitest、jsdom、@testing-library/react。 |
| `ui/index.html`、`ui/model/index.html` | Create | 两个窗口入口。 |
| `ui/src/**` | Create | 从宿主 `src/coach/**` 迁入：`CoachView`、`tabs`、`shared`、`SettingsView`、`SidebarVisibility`、`hiddenEntries`、`types`、`coach.css`；transport 从 `@/shell/ipc` 换成 `plugin_rpc` 适配层；23 条测试迁到 `ui/src/coach/*.test.tsx`。 |
| `ui/src/transport.ts` | Create | 封装 `sidecar.call`、错误码映射、任务轮询、取消。 |
| `ui/src/tauri.ts` | Create | `__TAURI_INTERNALS__.invoke` + `__PLUGIN_TOKEN__` 的最小封装，参照待办插件 `ui/todo.js`。 |
| `ui/assets/` | Create | 迁入 4 张在用图片（`empty-period.png`、`empty-skills.png`、`empty-template.png`、`whale-offline.png`）与宿主 `styles.css` 的 `--blue*`/`--coral*`/`--fs-*`/`--font-ui`/`--dur`/`--ease` 变量副本；不迁 3 张 `wave-pattern*`。 |
| `ui/icon.svg`、`ui/icon-model.svg` | Create | 菜单与设置行图标，≤64 KiB。 |
| `plugin.json` | Create | 清单：两窗口、菜单、设置行、18 端点、`lifecycle: window`。 |
| `build.py` | Create | 一条命令完成 npm build、`windows-cargo.cmd build`、清单/zip 版本一致性校验、zip、sha256；失败非零退出；排除数据与密钥；`--check-version` 只做版本一致性检查并以非零退出表示不一致。 |
| `scripts/windows-cargo.cmd` | Create | 复制宿主脚本并改 pushd，保留对 `%*` 的转发，保证 MSVC/SDK 选择一致。 |
| `README.md` | Create | 安装、模型配置、只读范围、旧数据说明、已知限制。 |
| `NOTICE.md`、`LICENSE` | Create | 承接从宿主迁出的 Microsoft MIT 适配段与第三方声明。 |

P2 出口：本地 zip 安装后菜单出现；`coach` 与 `model` 两个窗口都能打开；侧栏全部标签页可用；8 个 RPC 方法与 18 个端点按文档返回；任何失败都给出上文的错误码，而不是未定义字符串。任一条不满足不进入 P3。

### P3 宿主商店改造（只放待办条目）

签名按包生成：`scripts/sign-packages.mjs` 为 `official/` 里每个 zip 生成同名 `.sig`，`plugin_signature.rs` 只负责“给定字节、签名与公钥返回布尔”。

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `src-tauri/src/plugin_signature.rs` | Create | ed25519 验签封装与内嵌公钥常量；只做“给定字节、签名与公钥返回布尔”，不解析 zip。 |
| `src-tauri/src/plugin_store.rs` | Rewrite | 删除 `TODO_ID`/`TODO_VERSION`/`include_bytes!`；新增目录扫描（`*.zip` + 同名 `.sig`）、逐包验签、同一文件句柄内完成大小/哈希校验与解压、读取包内清单、`install_official_at(zip)`、失败不 `prepare_replacement`；semver 比较决定“更新”或“已安装更高版本”；常驻授权改为“id 命中 `official-ids.txt` + `integrity: ok`”。 |
| `src-tauri/src/plugin_registry.rs` | Modify | 安装走 `versions/.staging-<pid>-<seq>/`，校验通过后原子替换 `current.json`，切换前不删活动版本；安装时记录文件清单与摘要；`list_at` 对 `engines.pet` 不匹配的插件保留条目并带原因；实现启动前的清单比对。 |
| `src-tauri/official-ids.txt` | Create | 常驻授权白名单，每行一个插件 id，`include_str!` 读入；文件放在门禁扫描的 `src-tauri/src/` 之外。 |
| `src-tauri/Cargo.toml` | Modify | 增加 `ed25519-dalek`。 |
| `src-tauri/src/lib.rs` | Modify | `plugin_store_install` 参数从 `plugin_id` 改为 `zip_path` 并在 handler 里保持注册；`plugin_store_catalog` 改为扫描目录后返回。 |
| `src-tauri/src/commands.rs` | Modify | 若 `plugin_store_install` 的调用点在 `commands.rs`，同步签名；否则不改。 |
| `src-tauri/src/plugin_signature.rs` 测试 | Modify | 内联测试：正确签名通过、篡改一字节失败、缺 sig 失败、开发公钥不在 release 构建中。 |
| `src-tauri/src/plugin_store.rs` 测试 | Modify | 内联测试：目录扫描、同名 `.sig` 匹配、semver 比较、坏 zip 拒绝、`.staging-*` 清理。 |
| `src-tauri/tauri.conf.json` | Modify | `bundle.resources` 增加 `official`；验收标准是安装包里存在 `official/todo-0.9.58.zip` 与 `todo-0.9.58.sig`，用解包检查。 |
| `official/todo-0.9.58.zip` + `todo-0.9.58.sig` | Create | zip 从 `src-tauri/resources/todo-real-0.9.58.zip` 复制一次并签名；`resources/` 里的历史包保留不动。 |
| `scripts/generate-signing-key.mjs` | Create | 生成 ed25519 密钥对，写出 `signing-key.json`；不写入仓库。 |
| `scripts/sign-packages.mjs` | Create | 读 `SIGNING_KEY` 指向的私钥文件，为 `official/` 里每个 zip 生成同名 `.sig`（去 `.zip` 加 `.sig`）；`--check` 缺 sig 或验签失败都返回非零。 |
| `src/shell/pluginApi.ts` | Modify | `StoreEntry` 增加 `sha256`、`sizeBytes`、`hasSidecar`、`installed`、`compatible`、`reason`、`verified`；目录错误类型单独返回。 |
| `src/pluginStore/PluginStoreView.tsx` | Modify | 已安装列表与目录分开加载，目录失败只出警告；`installable=false` 禁用并说明；空态文案改为通用“没有可安装的插件”；显示哈希前 12 位与体积（字节）；semver 比较后显示“更新”或“已安装更高版本”；文件缺失时显示“修复/重新安装”；`integrity: modified` 的已装插件显示“文件已修改，需重装”；安装前弹确认框，内容取自包内清单（`permissions` 对象与是否存在 `sidecar`）。 |
| `src/pluginStore/PluginStoreView.test.tsx` | Modify | 新增：目录缺失、签名错误、坏哈希、版本不匹配、目录降级、本地安装仍可用。 |

### P4 宿主删除与切换（同一次发布）

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `src-tauri/src/coach.rs`、`coach_ai.rs`、`coach_insights.rs`、`llm.rs`、`templates.rs` | Delete | 已迁入插件仓库；宿主不再编译任何复盘代码。 |
| `src-tauri/src/lib.rs` | Modify | 删除 5 个 `mod`、`AiState`、16 条命令注册；新增边界测试 `host_has_no_coach_commands`。 |
| `src-tauri/src/commands.rs` | Modify | 删除 `open_coach_window`、`open_settings_window`；`matches!(label, ...)` 收敛为 `{pet}`；`open_plugins_window` 的守卫去掉 `settings`/`coach`。 |
| `src-tauri/build.rs` | Modify | `COMMANDS` 移除 16 条（注意实际路径是 `src-tauri/build.rs`，不是 `src-tauri/src/build.rs`）。 |
| `src-tauri/permissions/autogenerated/*.toml` | 不单独删除 | 这些是 `tauri-build` 生成物，真源是 `build.rs` 的 `COMMANDS`；改完 `COMMANDS` 后重建，提交生成结果。 |
| `src-tauri/capabilities/default.json` | Modify | 删除 `coach`、`settings` 窗口与 16 项权限；保留 `open_plugins_window`；第 4 行 description 里的 `coach`/`settings` 文案一并删除，否则新门禁会自红。 |
| `src-tauri/Cargo.toml` | Modify | 删除 `rusqlite`、`regex`、`windows` 的 Security 两项；保留 `windows` 其余 feature。 |
| `src/App.tsx` | Modify | 删除 `coach`、`settings` 两条路由与两个 import。 |
| `src/shell/ipc.ts` | Modify | 删除 `coachApi`、`modelApi`、templates 接口、`openCoachWindow`、`openSettingsWindow` 与 `@/coach/types` 导入。 |
| `src/pet/PetView.tsx` | Modify | 删除硬编码菜单项、`openCoach`、`openModelSettings`、`CoachIcon`；`BASE_ROWS` 保持 1（它只数插件数），菜单只来自插件清单。 |
| `src/pet/PetSettings.tsx` | Modify | 删除“模型设置…”行；行数基线仍按已装插件设置行计算。 |
| `src/pet/PetIcons.tsx` | Modify | 删除 `CoachIcon`。 |
| `src/pet/popupLayout.ts` | Modify | `SETTINGS_SIZE.height` 346 → 292（减一行 54 px）；`menuBox` 注释里的“base four rows”改为“base three rows”（一个插件 + 插件商店 + 设置），`MENU_SIZE` 不变。 |
| `src-tauri/src/surface.rs` | Modify | `Settings` 基线 542 → 488（减 `SETTINGS_ROW_HEIGHT` 54）；同文件测试里 `(344.0, 542.0)` 断言同步改为 `488.0`；`Menu` 基线不变。 |
| `src/coach/**` | Delete | 已整体迁入插件仓库；4 个测试文件一并删除，23 条用例迁到插件仓库。 |
| `src/pet/PetView.test.tsx` | Modify | 重写四类断言：菜单只由清单驱动、无模型设置入口、设置基线、插件行渲染。 |
| `src/pet/PetSettings.test.tsx` | Modify | 按钮列表改为不含“模型设置…”。 |
| `src/pet/popupLayout.test.ts` | Modify | 基线数字同步为 292；该文件确实存在。 |
| `desktop-companion/PRODUCT.md` | Modify | 删掉把“AI 协作复盘窗口”当作核心旅程与设置窗口样式根的描述（`:10`、`:25`、`:28`）。 |
| `desktop-companion/docs/README.md` | Modify | 更新指向 `.project-to-act/docs/desktop-companion-coach.md` 的入口，改为指向插件仓库。 |
| `.project-to-act/docs/desktop-companion-coach.md` | Modify | 标注“设计已迁至插件仓库”，保留历史决策；更新 `docs/README.md` 登记。 |
| `scripts/check-host-boundary.mjs` | 不新增（P1 已创建） | 扫描宿主 `src/`、`src-tauri/src/`、`src-tauri/build.rs`、`capabilities/`、`tauri.conf.json`，出现 `coach`、`复盘`、`model_settings`、`model_connection`、`test_model_connection`、`templates`、`list_templates`、`open_coach` 即失败；同时扫描 `capabilities/` 的 `allow-*` 名。P4 起严格模式应为 0 命中。 |
| `package.json` | Modify | 把 `check:boundary` 接入 `npm test` 前置；仓库没有 CI，这是唯一门禁入口。 |
| `official/coach-0.1.0.zip` + `coach-0.1.0.sig` | Create | 加入复盘包并签名。 |
| `src-tauri/resources/todo-real-*.zip` | 不删 | 作为历史证据保留；`0.8.0` 被 `spikes/P4A-REAL-3-REPORT.md` 按路径引用。 |
| `THIRD_PARTY_NOTICES.md` | Modify | Microsoft MIT 适配段随代码移出宿主，宿主声明同步删除，仓库内声明改指向插件仓库。 |
| 版本锚点 | 本次不改 | 保持 `CARGO_PKG_VERSION = 0.1.0`、两个插件 `engines.pet` 一致。改成产品号单列为后续项：必须同时更新两个清单、升插件版本、重打包重签，并让不兼容在商店可见。 |

### P5 文档与台账

示例插件在 P1 出口就已可用（见 P1 表），本节只补文档与台账。

| 文件 | 动作 | 说明 |
| --- | --- | --- |
| `docs/plugins/README.md` | Create | 契约文档索引与阅读顺序。 |
| `docs/plugins/manifest.md` | Create | 清单字段、默认值、校验规则、保留窗口 id、`permissions` 当前不生效、`engines.pet` 与宿主版本的关系。 |
| `docs/plugins/rpc.md` | Create | 8 个方法（含 `sidecar.restart`）、令牌、`{code, message, retryable}` 错误信封、调用时序（安装 → 开窗 → 侧车就绪 → 首次调用）。 |
| `docs/plugins/sidecar.md` | Create | 启动参数与四个占位符、`.py` 与 exe 两类包的启动规则与前置依赖、令牌、`/health` 必须 JSON 且用 GET、端点白名单、`{id}` 语义、超时与上限、优雅退出、日志位置、长任务与并发要求。 |
| `docs/plugins/packaging.md` | Create | zip 布局、条目与体积上限、图标规则、版本一致性、`official/` 与签名流程、禁用内联脚本。 |
| `docs/plugins/security.md` | Create | 用户权限侧车、同源存储、CSP、密钥归属、未验证标记、官方安装也显示权限确认。 |
| `docs/README.md` | Modify | 登记 `docs/plugins/` 与示例；修正指向已作废协议的入口。 |
| `docs/designs/plugin-architecture.md` | Modify | 顶部标注“决策记录，字段以 `docs/plugins/` 与源码为准”；改写 §8、`:511-683` 实施表、`:695` P5 行与 12 处“v1.1 宿主内复盘”表述。 |
| `README.md`（`desktop-companion/`） | Modify | 删除“新增插件只改 `src/plugins/index.ts`”“群务台是唯一数据来源”等过期描述。 |
| `AGENTS.md`（工作区根） | Modify | 更新项目状态、插件版本、构建步骤、已知坑分工（宿主持久坑与插件仓库坑分离）。 |
| `.project-to-act/PROJECT_PROGRESS.md` | Modify | 记录本次阶段与证据 ID。 |
| `.project-to-act/PROJECT_VERSIONS.md` | Modify | 新增宿主版本行、两个插件版本行、宿主↔插件兼容矩阵。 |
| `.project-to-act/PROJECT_FEATURES.md` | Modify | 改写复盘条目为外部仓库插件，新增契约文档与 catalog 商店条目。 |
| `.project-to-act/PROJECT_ACCEPTANCE.md` | Modify | 新增证据与验收条目，续 E-079 起；先补上被引用但缺失的 E-067 索引行。 |
| `.project-to-act/PROJECT_OVERVIEW.md` | Modify | 增加“纯宿主边界”与“商店改读签名目录”两条决策。 |
| `.project-to-act/docs/README.md` | Modify | 登记新方案文档。 |

### Verification Plan

* **快照门槛**：P4 之前 `git status` 干净或快照可还原；P4 提交必须同时包含删除与 `official/` 条目。
* **宿主构建**：退出桌宠后 `npm test`、`npm run build`、`src-tauri\scripts\windows-cargo.cmd check`、`test --lib`、`build` 全绿。
* **边界门禁**：`node scripts/check-host-boundary.mjs` 退出码 0；`grep -rn "coach" src/ src-tauri/src/` 0 命中（门禁脚本与测试自身用拼接字符串构造关键字）。常驻白名单在 `src-tauri/official-ids.txt`，不在扫描范围内。
* **测试基线**：删除后重跑并记录。当前实测 Rust 57 passed / 4 ignored（61 个 `#[test]`），去掉 24 条可运行的 coach 测试后为 33 passed / 0 ignored；前端 140 → 117。数字以 `npx vitest run --reporter=verbose` 与 `test --lib` 实际输出为准。
* **插件仓库**：`scripts\windows-cargo.cmd test --locked`（不要用裸 `cargo`）、`npm --prefix ui test`、`npm --prefix ui run build`、`python build.py`、`python build.py --check-version` 全绿；zip 内不含数据、日志、密钥。
* **契约与 CSP**：装 `examples/hello-plugin`，逐个调通 8 个方法（`ping`、`plugin.info`、`window.open`、`window.close`、`sidecar.status`、`sidecar.health`、`sidecar.call`、`sidecar.restart`），以 DevTools Console 无 CSP 拒绝日志为准；删掉 `http://ipc.localhost` 后同一调用必须失败（Windows 上 `invoke` 走这个源；只删 `ipc:` 不会失败，要单独记录该观测）；页面里出现内联 `<script>` 时记录浏览器的拒绝观测（P5 写入 `security.md`），不靠白屏后猜。再装待办 0.9.58，逐页点开确认新 CSP 未影响在产插件。
* **签名链路（P4 出口）**：`node scripts/sign-packages.mjs --check` 对 `official/` 每个 zip 通过；篡改 zip 一个字节后验签失败；删除 `.sig` 后该包显示“未验证”且拿不到 `pet`；把新的 `coach-<v>.zip` 与 `.sig` 放进 `official/`、不动 exe，重开商店能看到并安装新版本；把已装 `current.json` 的 `source` 改成 `official`，`pet` 仍不启动。
* **完整性**：改已装 `versions/<v>` 里任一文件一个字节，重启后 `integrity` 变为 `modified`、常驻侧车不启动；把文件改回或重装后恢复。
* **安装原子性**：同版本重装时旧目录在切换前仍可用；安装更低版本被拒并显示“已安装更高版本”；安装中强制结束进程后重启，`versions/` 里只有完整版本或 `.staging-*` 残留，`current.json` 仍指向可用版本。
* **并发上限**：把清单 `sidecar.limits.maxInFlight` 设为 1，同时发两个 `model.test`，第二个返回 `BUSY`；长任务期间 `job.status` 与 `job.cancel` 仍可调用。
* **日志与修复**：侧车日志超过 4 MiB 后生成 `.1` 且主文件重新开始；删除已装侧车 exe，商店显示“修复/重新安装”，点击后恢复可用。
* **干净机器验收**：只用 `desktop-companion.exe + official/` 启动；商店显示待办与复盘；未装复盘时菜单无入口；安装后入口出现、侧栏全部标签页逐一打开并出数、窗口无白屏、任务管理器只有 `coach-sidecar.exe` 无终端；卸载后入口消失、数据保留；重装后模板、隐藏项、`hasKey` 恢复。
* **长调用**：90 秒请求期间拖动、右键、设置各 10 次均可用；`job.status` 每次响应小于 4 KiB；取消 1 秒内生效且到桩服务的连接关闭；关窗后 2 秒内无 `coach-sidecar.exe`；连开连关 10 次无进程泄漏。
* **关窗中断**：90 秒任务开始 10 秒后关掉全部插件窗口，界面显示静态提示；重开后不出现“恢复上一次分析”的入口，也不残留半成品消息。
* **侧车重试**：窗口打开时杀掉 `coach-sidecar.exe`，点重试后进程在 5 秒内回来；把启动参数改坏，UI 显示 `lastError` 里的真实 stderr 行；探针挂起时重试会重启进程，不只刷新状态。
* **降级路径**：删除/改坏 `official/` 里的 zip 与 `.sig`；无 ZCode 库；侧车立即退出；健康检查挂起（宿主最多约 40 秒后报错，期间窗口显示加载态与重试）；四种情况都不拖垮宿主。
* **不兼容插件**：把已装插件的 `engines.pet` 改成不匹配范围，重启后菜单不显示、商店显示“不兼容”与原因，不静默消失。
* **回滚**：插件回滚到上一版后数据可读，`dataVersion` 更高时拒绝启动并提示；宿主回滚到旧版后内置复盘与旧 `model.json`/`templates.json` 仍可用。
