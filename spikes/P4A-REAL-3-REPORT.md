# P4a-real-3 真实迁移 gate、采集接管与任务操作报告

日期：2026-11-21  
范围：桌宠插件化 v1 / 待办插件 0.8.0  
确认：用户明确要求「进行下一步和停止旧服务」后执行。

## 1. 结论

- 旧群务台已停止，8765/8766 释放；未注册的 `NapCat-QQ`、`NoticeHub`、`QQ-Live-Digest`、`NapCat-QQ-Watchdog` 计划任务和 HKCU/HKLM 启动项均未发现，停止后不会被自动拉起。
- 真实迁移已应用：旧库冷复制到插件 `migration/runs/20261121-154714-ae036b/active`，计数/最大 ID/媒体抽样与旧库一致，旧库哈希在迁移前后保持 `bf0aa60d…`。
- 插件 0.8.0 的 sidecar 以 `plugin-active` 为源；看板显示「插件数据 · 已迁移」，4 条待办（候选 2 / 未完成 2）。
- 采集器已在 sidecar 内接管：OneBot 监听 8765（web 8766 关闭），钉钉读取器完成首次密钥扫描后每 30 秒回放 WAL（0 帧），微信读取器完成扫描（0 条新消息），活动库 `wal_state` 已写入。
- 按用户随后要求，QQ 已用 NapCat loader 重启：QQ PID `52108`、API 3001 `online/good`、OneBot 事件已送达插件 8765；旧群务台没有被带起。
- 0.8.0 的 sidecar 声明 `lifecycle: pet`：桌宠启动即自动拉起 sidecar/采集器，不需要打开待办窗口；关闭最后一个插件窗口后 sidecar 仍保持，直到桌宠退出。实测无窗口启动时 OneBot 8765 仍由 sidecar 持有，关窗后进程不退出。
- 任务操作端点已从只读改为可写：确认/完成/忽略/重开写入插件 active 库；在冻结副本上验证了 candidate→open→done→reopen、非法动作 400。
- 宿主关闭 sidecar 的宽限期从 2 秒提高到 10 秒；实测 sidecar 在 1–6 秒内完成 `shutdown requested → stopped`，不再被强杀。
- 本轮未替换生产 exe；当前运行的是 `src-tauri/target/debug/desktop-companion.exe`。

## 2. 前置与安全边界

- 旧安装：`C:\Users\34292\AppData\Local\Programs\notice-hub-v1.1.0`，版本 1.1.0。
- 旧服务进程：`QQ-Notice-Hub.exe` PID 61192 拉起 `noticehub.exe` PID 55992；8766 为旧网页，8765 为 OneBot。
- 冷备份：`desktop-companion/nh-tmp/legacy-frozen/20261121-153653/`。
  - `data` 共 703 个文件、171,556,677 字节；
  - `digest.sqlite3` SHA-256 `bf0aa60da17ee930f3a2416c8b9671a56cdf32b88582c41ac8f95c909073078c`，`integrity_check=ok`；
  - 4 条待办（candidate 2、open 2），最大 ID 11，19 条消息；
  - `.env` 与 `LOCAL-FIX.txt` 另行冷备；治理记录不记录密钥值。
- 迁移只复制插件运行所需的本机数据（SQLite、媒体索引/blob、`chaoxing.cookie`），不把 NapCat/更新包/快照等 171MB 全量塞进插件 active；插件包本身不含任何用户数据。
- 旧库在迁移、采集器运行和任务操作验证后仍与冷备份同哈希；旧安装未被写入。

## 3. 停止旧服务

1. 先停启动器 PID 61192，再停服务 PID 55992。
2. 验证 8765/8766 不再监听，`noticehub`/`QQ-Notice-Hub` 进程不存在。
3. 检查四个计划任务：均为「未注册」；启动文件夹与 HKCU/HKLM Run 无群务台条目。
4. 未删除旧安装、未改动 `.env`、未改旧库；旧服务可在回滚时手动重启。

## 4. 真实迁移

- 运行 ID：`20261121-154714-ae036b`。
- 插件数据：`C:\Users\34292\AppData\Roaming\com.desktopcompanion.pet\plugins\com.desktopcompanion.todo\data\migration\runs\20261121-154714-ae036b\active\data`。
- `migration/current.json`：`active=active`、`applied=true`、`previousActive=baseline`。
- 校验：
  - baseline/active 计数 total 4、maxId 11、byStatus candidate 2 / open 2；
  - 迁移标记只写入 active，baseline 无标记；
  - 媒体抽样哈希一致；
  - 沙箱 sidecar 读取 active 成功，看板 total 4；
  - 旧库与媒体索引迁移前后哈希一致。
- 迁移要求 8765/8766 均无监听；迁移后 8765 由插件采集器持有，preflight 会识别 `applied`，不再误报「旧服务仍在运行」。
- 回滚路径：sidecar 先停采集器，再把指针切回 `legacy`；旧安装与旧库保持原样。冻结副本上的离线测试已验证 `apply → rollback` 后 `active_source` 为空、active 数据保留。

## 5. 插件与宿主

| 项目 | 值 |
|---|---|
| 待办插件版本 | 0.8.0 |
| 插件包 | `desktop-companion/nh-tmp/todo-real-0.8.0.zip` |
| 插件包 SHA-256 | `ef8e825f641e3140946aa5c91d06b2e2f1b9d65aaf6d9c2618c86d37a6d93204` |
| 内嵌官方包 | `src-tauri/resources/todo-real-0.8.0.zip`（同哈希） |
| previous | 0.7.0（0.6.x 也保留） |
| 采集依赖 | `runtime/_vendor` 内置 qq-botpy 1.2.1 及其依赖 |
| 宿主改动 | sidecar 停止宽限期 20×100ms → 100×100ms（10 秒）；安装/回滚后重启持久 sidecar |
| 持久 sidecar | 清单 `sidecar.lifecycle=pet`；桌宠启动即拉起；关最后插件窗口不停止，桌宠退出才停止；仅 `source=official` 的包获准，本地未验证包仍按窗口生命周期 |

0.7.0 清单新增 `tasks.action`（POST `/api/tasks/action`）和既有 `migration.apply`；UI 增加确认/完成/忽略/重开按钮，按 active 源显示「已连接 · 可操作」。

## 6. 采集接管

- sidecar 启动日志：`starting mode=p4a-real-3 legacy=found app_version=1.1.0`、`snapshot rebuilt source=plugin-active`。
- `collector started ... onebot=True dingtalk=True wechat=True chaoxing=True`。
- OneBot 接收器：`http://127.0.0.1:8765/onebot/event`；8766 未监听（旧网页未启动）。
- 钉钉读取器：
  - 首次需要重建密钥/快照，约 2 分钟完成；
  - 首次 `钉钉本次 WAL 回放 628 帧`，之后每 30 秒 `0 帧`，状态 `数据库未变化，跳过`；
  - `last_read_at` 持续推进。
- 微信读取器：完成 contact/message 分片密钥扫描，`0 条消息`，之后 `微信本地库无变化`。
- 学习通读取器：按低频率轮询启动；当前状态不暴露独立 `is_alive` 字段，未作为本轮通过条件。
- 活动库 `dingtalk_sync.wal_state` 已更新到 frame 628；消息仍为 19 条、待办 4 条，说明本轮没有新消息，而不是采集器未运行。
- 旧服务停止前日志同样显示 NapCat API 3001 连接被拒；QQ/NapCat 引擎离线是迁移前既有状态，不是本轮停止服务造成的回归。

### 6.1 QQ/NapCat 恢复（用户请求）

- 用户要求重新用「QQ + notice-hub」方式打开 QQ 后，关闭了当时未加载监听的 8 个 `D:\QQ.exe` 进程（先尝试窗口关闭，10 秒未退出后强制结束），用 `napimain.exe` + `napiloader.dll` + `nativeLoader.cjs` 重新拉起 QQ。
- QQ 主进程 PID `52108`，`napiloader.dll` 已加载；NapCat API `http://127.0.0.1:3001/get_status` 返回 200，`online=true`、`good=true`。
- NapCat 的 OneBot 事件客户端指向 `http://127.0.0.1:8765/onebot/event`，令牌与插件 sidecar 的 `NOTICEHUB_ONEBOT_TOKEN` 一致；插件已实际收到事件并记录「忽略白名单外的群」，证明实时事件链路已打通。
- 未启动旧群务台 `noticehub.exe`/`QQ-Notice-Hub.exe`，8766 仍关闭，旧服务没有被 NapCat 重启带起。

## 7. 任务操作

在冻结副本 active 上通过真实 sidecar HTTP 端点验证：

| 动作 | HTTP | 结果 |
|---|---|---|
| `confirm` | 200 | id 6 candidate → open；candidate 2→1、open 2→3 |
| `done` | 200 | open → done；done 0→1 |
| 非法动作 | 400 | `unsupported action` |
| `reopen` | 200 | done → open |

迁移未应用时端点返回 409/只读，不会写旧库；迁移后写 active 库，随后强制重建快照。生产任务未在本轮点击修改，避免未经确认改变用户待办状态。

## 8. 关闭与清理

- 宿主旧逻辑 2 秒后强杀 sidecar；采集器 `service.stop()` 需要更久。改为 10 秒后：
  - 15:57:03 `shutdown requested` → 15:57:09 `stopped`（6 秒）；
  - 16:06:36 `shutdown requested` → 16:06:37 `stopped`（1 秒）。
- 0.8.0 的 `lifecycle: pet` 改变了窗口生命周期：关闭最后一个插件窗口后 sidecar 仍运行（实测 board 关闭后 PID 与 8765 仍在）；只有桌宠退出才 `stop_all`，采集线程和 OneBot 随之停止。
- 旧服务未恢复；如需回滚，先退出桌宠/停采集器，再执行 `migration.rollback`，然后用旧安装启动器恢复旧服务。

## 9. 测试与构建

- Rust：`cargo test` 50 passed、4 ignored。
- 前端：Vitest 18 个文件、129 tests passed。
- 宿主：`cargo build`（debug）通过；`plugin_store` 官方包安装测试通过。
- 真实迁移、采集器启停、任务端点、preflight applied 判定均已实跑。
- QQ/NapCat 恢复：`get_status` 200（online/good），NapCat 事件客户端令牌与 sidecar 一致，插件 sidecar 日志出现 OneBot 事件处理记录。

## 10. 证据文件

- 迁移记录：`...\data\migration\runs\20261121-154714-ae036b\migration.json`
- 指针：`...\data\migration\current.json`
- sidecar 日志：`...\logs\sidecar.log`
- 采集日志：`...\logs\collector\noticehub.log`
- 冷备份：`desktop-companion/nh-tmp/legacy-frozen/20261121-153653/manifest.json`
- 看板截图：`desktop-companion/nh-tmp/board-applied.png`
- 迁移页截图：`desktop-companion/nh-tmp/migration-tab-062.png`

## 11. 遗留与风险

- NapCat 已按用户请求恢复：QQ PID 52108、API 3001 online/good、OneBot 事件已到达插件 8765；但恢复后尚未出现白名单群的新消息，QQ 侧“新消息→新待办”仍未端到端证明。
- 本轮没有新的钉钉/微信消息到达，采集器“接线和读取”通过，但“新消息→新待办”未再次端到端证明。
- 密钥仍由 sidecar 读取旧安装 `.env`；按插件 DPAPI 保管、sidecar 只经 stdin 接收尚未实现。
- 推送通道当前为空（`push_channels=[]`），采集器不会主动推送；若用户需要推送，需要后续在管理页配置。
- 采集器随桌宠进程运行，桌宠退出即停止采集；自动退避重启、NapCat 附着/自启、8765/8766 冲突处理未做。
- 生产 exe 未替换；远程更新源、包签名、卸载删除数据选项未做。
- 任务操作已在隔离副本验证，生产库未写入；UI 按钮已随 0.8.0 安装，但受窗口遮挡未做生产点击截图。

## 12. 待办窗口最小化恢复黑屏修复

- 用户反馈待办界面卡住。检查发现该窗口处于最小化状态，恢复后内容区全白/全黑，窗口不响应关闭；同时 sidecar `/health` 2ms 返回 401、采集器每 20–30 秒持续写日志，证明数据与采集未卡死。
- 用 Win32 最小化→恢复复现：恢复后截图为全黑；按 F5 后页面立即恢复，说明是 WebView2 最小化恢复后的合成表面未重绘，不是页面 JS 或数据库阻塞。
- 宿主修复：记录插件窗口 `Resized(0,0)`（最小化）；恢复为非零尺寸时调用一次 `webview.reload()`，并立即从集合移除，避免循环。仅对 `plugin-*` 窗口生效。
- 验证：最小化→恢复后 3.5 秒截图显示看板完整（`fix-after-restore.png`），快照时间刷新；Rust 50 passed/4 ignored。
- 兜底：若再遇到黑屏，F5 可立即恢复；自动 reload 已在宿主生效。

## 13. 插件窗口白屏修复（2026-11-21）

- 用户反馈待办窗口再次白屏。现场：窗口 `待办 · 桌面伙伴` 可见但内容区全白；`EnumChildWindows` 只有 `WRY_WEBVIEW` 和 0x0 的 `Chrome_WidgetWin_0`，没有 `Chrome_WidgetWin_1` / `Chrome_RenderWidgetHostHWND`；另有一个顶层 `about:blank` 的 `Chrome_WidgetWin_1`。桌宠窗口自身正常。
- 根因：`plugin_open_window` 是同步 Tauri command，在 WebView2 的 IPC 回调里直接 `WebviewWindowBuilder::build()`。新 WebView2 控制器重入创建时浏览器窗口落成顶层 `about:blank`，没有挂进插件窗口，留下空壳白屏。桌宠窗口在启动时创建，所以不受影响。
- 修复：
  - `plugin_open_window` 改为 async，经 `spawn_blocking` 执行 `open_plugin_window`，让 Tauri 在 IPC 回调返回后到主线程创建窗口。
  - 创建失败时销毁残留窗口并清理 session，不再留白窗。
  - 新增 `schedule_ready_check`：1.5 秒后检查窗口内是否有非零尺寸的 `Chrome_RenderWidgetHostHWND`；缺失则销毁并重试一次。已存在的空白窗口再次打开时也走同一检查。
  - `Cargo.toml` 增加 `Win32_UI_WindowsAndMessaging`；重试记录写到 `%LOCALAPPDATA%\com.desktopcompanion.pet\plugin-window.log`。
- 验证：
  - 重新构建 debug exe（SHA-256 `1B51CF40…`），从桌面快捷方式启动，右键桌宠→待办；窗口内出现 `Chrome_WidgetWin_1` / `Chrome_RenderWidgetHostHWND`，看板显示 4 条待办与「已连接 · 可操作」，`plugin-window.log` 无重试记录（`board-fixed-async.png`）。
  - 关闭后再次右键打开，渲染器仍在；最小化→恢复后看板正常（`board-restored-fixed.png`）。
  - Rust 50 passed / 4 ignored。
- 遗留：看板头部的「只读」徽标是 HTML 静态文本，`data.writable=true` 时也不会变；属显示文案问题，不影响写入，下次插件版本修正。

## 14. sidecar 终端窗口修复（2026-11-22）

- 用户反馈点击「待办」会先弹一个终端窗口。检查：sidecar 由宿主以 `python.exe`（控制台程序）启动，`plugin_sidecar::start` 未设置 `CREATE_NO_WINDOW`，GUI 宿主每次拉起 sidecar 都会分配控制台窗口。
- 修复：`plugin_sidecar.rs` 在 `Command` 上设置 `creation_flags(0x08000000)`（`CREATE_NO_WINDOW`），Python 与非 Python sidecar 都生效；stdin/stdout 管道不变。
- 验证：从桌面快捷方式启动，sidecar `pid=43256` 无任何窗口；杀掉 sidecar 后点击「待办」，宿主按需重启 `pid=20780`，仍无窗口；看板出现 `Chrome_WidgetWin_1`/`Chrome_RenderWidgetHostHWND`，显示 4 条待办与「已连接 · 可操作」。
- 未改插件包与数据；生产 exe 未替换。
