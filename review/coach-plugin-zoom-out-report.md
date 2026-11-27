# AI 协作复盘拆分 · Stage 5 初始 Zoom Out 报告

* **Target:** `docs/designs/coach-plugin.md`（554 行）
* **Range:** 全文；`FeatureRange` 1–417，`DetailedRange` 418–554
* **Date:** 2026-11-26
* **Reviewers:** egm-zoom-out、egm-inventive-catalyst
* **Baseline:** `concepts_brief-coach-split.md`、`plugin-architecture.md`、`pluginization-context.md`、工作区 `AGENTS.md`、待办插件 `plugin.json` / `build.py` / `ui/todo.js`

## 结论

文档的主线成立，数字核算基本准确（5,831 行 Rust、3,645 行前端、18 个端点、40→24 命令、56→32 测试）。问题集中在三处：

1. 契约细节有三处会直接做错：CSP 打断插件唯一通信通道、端点表缺 method 且 `/health` 方法与探针不符、`engines.pet` 与 P4 版本对齐冲突。
2. 签名方案解决不了它声称要解决的问题：威胁模型里攻击者已能替换 exe；目录仍随宿主发布，复盘升级仍要重发宿主。
3. 若干代价只是从宿主搬到插件，没有消除：长任务、取消、迁移、传输层错误码。

## 阻断项

| ID | 问题 | 证据 | 建议 |
| --- | --- | --- | --- |
| 🔴 ZO-B1 | 拟议 CSP `connect-src 'self'` 会拒绝 `__TAURI_INTERNALS__.invoke`。插件页 origin 是 `http://plugin.localhost`，宿主通信走 `ipc:` / `http://ipc.localhost`。 | 文档 `:136`；`src-tauri/tauri.conf.json:32`；`plugin_host.rs:452` | CSP 从宿主策略派生，只增不减：`connect-src 'self' ipc: http://ipc.localhost`。加一条正向测试与一条反向测试（删掉 `ipc:` 必须失败）。 |
| 🔴 ZO-B2 | 18 端点表没有 method 列，且文中断言“全部为 POST”；但宿主就绪探针用 GET，`sidecar.health` 也是 GET。照文档实现，`/health` 对探针返回 405，宿主重试后杀进程。另外 `manifest.sidecar.health.path` 与 `endpoints[]` 是两套机制，文中混为一行。 | 文档 `:202-223`；`plugin_sidecar.rs:87-101`、`:194-221`；`plugin_registry.rs:123-131` | 表格加 method 列；`/health` 标 GET 并写明它由 `health.path` 独立配置，不依赖 `endpoints[]`。 |
| 🔴 ZO-B3 | `engines.pet` 与 P4 版本对齐冲突。复盘清单写 `>=0.1.0, <0.2.0`，P4 把宿主版本改为产品号，只同步了待办一侧；P4 后商店安装复盘会被判不兼容。已装待办 0.9.58 也会被 `list_at` 跳过，而商店按“版本相等 = 已安装”渲染，不显示更新按钮，表现为菜单入口消失。 | 文档 `:196`、`:523`；待办 `plugin.json:7`；`plugin_registry.rs:560-569`；`PluginStoreView.tsx:261` | 二选一：本次不改宿主版本锚点；或改则同步两个插件清单、升插件版本、重打包重签，并让不兼容在商店可见。 |
| 🔴 ZO-B4 | 签名没有覆盖它声称的威胁模型，也没有实现独立发版。能改 `official/` 的人同样能改 exe 或读同用户 DPAPI；目录随宿主安装包发布并由宿主脚本签名，复盘每升一版仍要改目录、重签、重发宿主。 | 文档 `:36`、`:189`、`:391`、`:491`；`concepts_brief-coach-split.md:122` | 二选一：信任根下移到包（每个 zip 或包内 descriptor 各自签名，商店扫描验签，catalog 退化为展示索引）；或放弃签名，改宿主内置常驻 id 白名单。不能维持现状描述。 |
| 🔴 ZO-B5 | P3 标为“可发布”，但前提是未决的密钥归属与备份流程；同一文档又说丢钥要发一次宿主版本。 | 文档 `:267`、`:61`、`:392` | 密钥归属有答案前，P3 不发布；或把 P3 并入 P4，只保留一次发布。 |

## 重要项

| ID | 问题 | 证据 | 建议 |
| --- | --- | --- | --- |
| 🟡 ZO-M1 | `lifecycle: window` 下关窗即停侧车，进行中的 90 秒任务与结果一起丢失。CUJ3 只说“不残留半成品”，没说任务会丢。 | 文档 `:200`、`:44`、`:225` | 任务记录落 `${dataDir}/jobs/`，重启后标记 `interrupted`，UI 提示“上次分析已中断”。 |
| 🟡 ZO-M2 | “窗口先开、失败可见”只有一半：`sidecar.status` 没有 `lastError`，7 个方法里没有重启动作，UI 的“重试按钮”无可调用。 | 文档 `:134`；`plugin_host.rs:597-648`；`plugin_sidecar.rs:257-272` | `sidecar.status` 返回 `lastError`（stderr 尾部，脱敏限长）与 `restartAttempts`；重试用 `window.close` + `window.open` 触发 `ensure`。 |
| 🟡 ZO-M3 | 迁移放在绑定端口前，与 brief 决策 12“`/health` 不依赖迁移结果”冲突；写一半被杀会因“文件已存在”永久跳过。 | 文档 `:240-246`；`concepts_brief-coach-split.md:181` | 先起服务、`/health` 200；迁移作后台任务；写 `.tmp` 后 rename；`migration.json` 用 `pending/done/failed`；`templates.list` 在 pending 时返回“导入中”。 |
| 🟡 ZO-M4 | `job.status` 同时返回进度与结果，上限 8 MiB，每 500 ms 轮询；等待期间反复搬大包。 | 文档 `:211`、`:225`、`:380-381` | 拆成 `job.status`（<4 KiB）与 `job.result`（一次性），或加 `sinceSeq` 只回增量。 |
| 🟡 ZO-M5 | “取消 1 秒生效”只保证 UI 状态。`reqwest::blocking` 的 300 秒请求无法被另一线程中断，取消只能置标志，线程与连接继续存活。 | 文档 `:85`、`:225` | 侧车改异步 HTTP（drop future），或并发上限 1–2 并返回 `BUSY`。 |
| 🟡 ZO-M6 | 错误码只覆盖 HTTP 响应。超时、连接拒绝、端点不在白名单、令牌错误、侧车未运行都发生在 HTTP 之前，`plugin_rpc` 仍返回字符串。90 秒场景最可能出现的恰是超时。 | 文档 `:132`、`:142`；`plugin_host.rs:575` | 拒绝统一为 `{code, message, retryable}`，传输层与 HTTP 层共用，保留字符串兜底一个版本。 |
| 🟡 ZO-M7 | `${hostDataDir}` 让插件读 `${hostDataDir}/templates.json`，与拒绝 Alternative J 的理由（永久知道宿主路径与字段）是同一类耦合。 | 文档 `:139`、`:242-244`、`:332` | 把它定义为一次性冻结交接物：P4 后宿主源码不再写该文件，`migration.json` 记 `handoffVersion`，字段漂移记 `unsupported` 而非导入垃圾。 |
| 🟡 ZO-M8 | 签名只在安装瞬间有效。装完后改 `versions/<v>` 一个字节，`lifecycle: pet` 侧车下次启动照跑；宿主从不比对 `current.json` 里的 sha256。 | 文档 `:45`、`:187`、`:371` | 启动常驻侧车前重算目录哈希并与 `current.json` 比对，不匹配降级且不启动；注意待办 `_vendor` 体积，需要体积预算或 mtime 缓存。 |
| 🟡 ZO-M9 | 签名与开发调试互斥：debug 若也验签，每台开发机都要生产私钥；若跳过，跳过点离 release 只差一个 `cfg!`。 | 文档 `:61`、`:189`、`:491` | 独立开发密钥对，开发公钥只在 `cfg(debug_assertions)` 编译；release 构建断言二进制内没有开发公钥。 |
| 🟡 ZO-M10 | catalog 的 `hasSidecar`/`windowIds`/`permissions` 不与包内清单交叉校验，商店可能展示错误披露。 | 文档 `:168-173`、`:178-185` | 解压后逐字段与 `plugin.json` 比对，不一致拒绝；zip 已在第 5 步打开，无额外 I/O。 |
| 🟡 ZO-M11 | CSP 禁止内联脚本：旧管理页代理 `page.html` 有多段内联脚本，第三方照常见写法也会静默白屏。 | 文档 `:136`；`plugin_host.rs:721-759` | CSP 只加在插件包内文档响应；代理页单独策略；`security.md` 写明“禁止内联脚本”。 |
| 🟡 ZO-M12 | 把 `ensure` 挪到建窗之后，会与窗口 `Destroyed` 分支竞争：窗口先销毁 → 当时无侧车 → `stop` 空转 → 随后插入运行中的侧车，常驻泄漏。 | 文档 `:134`；`lib.rs:95-110` | 建窗前先占位（登记“启动中”状态），销毁分支要撤销占位并终止启动。 |
| 🟡 ZO-M13 | 不兼容插件会原样出现在右键菜单：`PluginView` 没有“不兼容原因”字段，菜单按 `windowIds.length > 0` 过滤。 | 文档 `:485`；`plugin_registry.rs:179-197`；`PetView.tsx:205` | `PluginView` 增加 `compatible`/`reason`，菜单与商店都按它过滤/展示。 |
| 🟡 ZO-M14 | 边界门禁关键字集小于 Goal 1：`test_model_connection` 不含 `model_settings`，`模板`/`templates` 也不在列表。 | 文档 `:42`、`:518` | 关键字集改为 `coach|复盘|model_settings|model_connection|templates|list_templates|open_coach`，并扫描 `capabilities/` 的 allow 名。 |
| 🟡 ZO-M15 | `.py` 侧车的启动规则没写进 `sidecar.md`：宿主用 Python 解释器启动并强制 `CREATE_NO_WINDOW`，而示例插件正是 Python。 | 文档 `:255`、`:540`；`plugin_sidecar.rs:148-170` | `sidecar.md` 增加“非 exe 包的启动规则与前置依赖”；示例说明需要 Python 3.11+。 |
| 🟡 ZO-M16 | “宿主等待上限 5 秒”与代码不符：50 次尝试，每次 700 ms 超时 + 100 ms 间隔，最坏约 40 秒。 | 文档 `:378`；`plugin_sidecar.rs:194-221` | 改成真实数字，或把等待上限做成可配并加总超时。 |
| 🟡 ZO-M17 | 功能对齐没有验收：文档自称侧栏 9 个标签页，但 Goals 与验证计划没有“9 个 tab 可用”这一条，而 P4 又不保留双入口。 | 文档 `:42-47`、`:362`、`:553-564` | 增加 CUJ 或验收项：安装后 9 个标签页逐一打开并出数。 |
| 🟡 ZO-M18 | 路径错误：文档写 `src-tauri/src/build.rs`，实际在 `src-tauri/build.rs`。 | 文档 `:503`；仓库实际路径 | 改正；门禁扫描路径同步。 |

## 次要项

| ID | 问题 | 证据 | 建议 |
| --- | --- | --- | --- |
| 🟢 ZO-N1 | `contributes.menu.window` 没有目标：菜单本来就打开第一个声明的窗口，复盘主窗已排第一。 | 文档 `:137`、`:197`；`plugin_registry.rs:772` | 可删；保留也行，但要在文档里说明“显式优于隐式”的代价是多一个字段与一条校验。 |
| 🟢 ZO-N2 | 窗口居中会顺带改变待办管理窗口的打开位置，没有目标支撑。 | 文档 `:138` | 只对 `role: popup` 之外的新窗口生效，或不做。 |
| 🟢 ZO-N3 | `woff2`/`webp` 没有目标，原文自己写“若要带”。 | 文档 `:140` | 删，等真需要再加。 |
| 🟢 ZO-N4 | 6 个 `templates.*` 端点里 `templates.use` 只给计数 +1。 | 文档 `:217` | 并入 `templates.save`，或删。 |
| 🟢 ZO-N5 | `docs/plugins/SITEMAP.md` 没有目标。 | 文档 `:535` | 删；契约文档用 `README.md` 做索引即可。 |
| 🟢 ZO-N6 | P0 spike #4（`base: './'`）已被待办插件证明；spike #5（验签耗时）没有决策价值。 | 文档 `:426`；待办 `plugin.json:40`、`ui/management/index.html:6` | 压到三到四项：`official/` 落点、Rust 侧车冷启动、30 天 payload 体积、同步 RPC 阻塞范围。 |
| 🟢 ZO-N7 | P5 的 `examples/hello-plugin/` 应在 P1/P2 出口就可用，而不是等 P4 删完最后一个内置消费者再验证契约。 | 文档 `:540` | 示例插件提前；文档留 P5。 |
| 🟢 ZO-N8 | `{pet, settings}` 是死标签：删掉 settings 窗口后守卫里不应再有它。 | 文档 `:502`；`commands.rs:298` | 一并收敛为 `{pet}`。 |
| 🟢 ZO-N9 | 占位符数量自相矛盾：`:139` 增加到五个，`:255` 仍写“四个”。 | 文档 `:139`、`:255` | 改为五个并逐项列出。 |
| 🟢 ZO-N10 | 8 MiB 与 16 MiB 阈值三处不一致：`:63` 说超过 8 MiB 加分页，`:208` 给 insights 16 MiB，`:381` 并排写。 | 文档 `:63`、`:208`、`:381` | 统一为“insights ≤16 MiB，超过则分页；进度 <4 KiB”。 |

## 两位评审的分歧

* **签名**：Zoom Out 认为签名不改变威胁模型，建议删除并改用宿主内置的常驻 id 白名单；TRIZ 认为信任根必须下移到包级签名，否则“目录即信任根”无法靠插件侧消除。两者都判定现状（目录级签名 + 随宿主发布）不成立，但给出的方向相反。这是本轮最需要作者裁决的一项。
* **侧车日志**：Zoom Out 认为它只服务诊断、没有目标；TRIZ 认为没有它就无法验证启动失败与 panic。按“诊断属于验收前提”处理，保留。
* **菜单 `window` 字段**：Zoom Out 认为多余；从契约可读性看显式字段减少隐式约定。按低优先处理，不阻塞。

## 需要作者裁决

1. **签名方向**：包级签名（TRIZ）/ 删除签名改用常驻 id 白名单（Zoom Out）/ 维持目录级签名并明确写出它不解决独立发版与后装篡改。
2. **版本锚点**：本次不改宿主版本；或改并同步两个插件、升版本、重打包重签，商店显示不兼容原因。
3. **P3 是否并入 P4**：合并可少一次发布与一轮安装形态验证，但会让“商店改造”与“删除 coach”落在同一个不可拆的发布里，回滚面变大。
4. **示例插件时机**：P1/P2 出口先做，还是按原计划放 P5。

## 复审增补（Stage 5 一次复审，2026-11-26）

复审结论：五条阻断项中，(a) CSP 已修出正确写法，(b) 端点方法列已补但 `/health` 归属表述仍有歧义，(c) 版本对齐改为本版不改并记录后果，(d) 签名降为 Open Questions 三选一，(e) P3 改为不单独发布。

复审同时发现三处**修改引入的新洞**，已在文档中修复：

1. 完整性校验的比对基准不存在（`current.json.sha256` 是 zip 摘要，不是目录哈希）→ 改为安装期逐文件清单，启动按清单比对 `versions/<v>`，删掉 mtime 缓存。
2. 迁移没有终态，干净机器会永久“导入中” → 改为绑端口前 O(1) 定终态，`templates.list` 只返回三种形状，pending 有尝试上限。
3. 中断恢复断言了 UI 拿不到的 jobId → 任务表只放内存，用 `settings.set` 存 `lastJobId`，`job.status` 返回文档化的 `job.unknown`。

已知取舍（记录在案，不再作为缺陷上报）：

- `${hostDataDir}` 保留。它不新增能力，但让迁移不硬编码宿主路径；权限披露不足的问题列为 Open Questions。
- 菜单 `window` 字段保留，理由写成“显式契约优于窗口顺序”。
- `management` 仍是宿主保留窗口 id，随旧框架清理另立一次处理。
- 商店卡片上的 `permissions` 可能与包内清单不同；安装确认以包内清单为准。
- 16 MiB 响应的 webview 峰值内存列入 spike 预算，超 3 倍改为分块取回。

残余阻断项：无。残余重要项：权限披露、`official/` 落点、签名裁决，均已进入 Open Questions，不再是文档内部矛盾。


