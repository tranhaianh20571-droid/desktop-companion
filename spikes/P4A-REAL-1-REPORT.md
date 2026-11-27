# P4a-real-1：真实群务台只读 sidecar 与看板

> 日期：2026-11-20
> 阶段：P4a-real-1（只读）
> 结论：通过。待办插件 0.2.0 从本地 zip 安装后，由清单启动真实 sidecar；sidecar 只读打开旧群务台数据库，在插件数据目录生成快照，看板显示真实待办。旧库、旧媒体、旧 `.env` 令牌均未被写入或读取；迁移与写操作未启用。

## 1. 边界

本阶段只验证「真实数据能被插件只读地展示」，不执行迁移：

- 不停止、不重启旧群务台服务，不修改旧安装目录。
- 不读取旧 `.env` 中的 web token、模型密钥、Cookie 或推送令牌；只解析 `DATA_DIR`、`GROUP_ALIASES`、`WECHAT_GROUP_ALIASES` 三类非密钥配置。
- 旧库用 SQLite `mode=ro` + backup API 复制到插件数据目录，所有读取和展示都基于快照；旧库只被读。
- 插件清单不声明 `tasks.action`、`migration.dry-run` 等写端点；宿主 `sidecar.call` 白名单直接拒绝。
- 不复制 `.env`、Cookie、日志或任何用户数据到插件包；`runtime/noticehub` 只是构建时复制的程序代码。

## 2. 实现

### 2.1 插件包

- 位置：`desktop-companion/spikes/plugins/todo-real/`
- 清单：`com.desktopcompanion.todo` v0.2.0，窗口 `board` 900×620（最小 480×380）
- 端点：
  - `GET /api/tasks` → `tasks.list`
  - `POST /api/snapshot/refresh` → `snapshot.refresh`
  - `GET /api/snapshot` → `snapshot.info`
  - `GET /api/migration/plan` → `migration.plan`
- sidecar：`bin/noticehub_sidecar.py`，Python 3.11；`runtime/noticehub` 为构建时复制的 notice-hub 程序代码（无用户数据）。
- 构建脚本：`desktop-companion/nh-tmp/build-todo-real.py`；产物 `desktop-companion/nh-tmp/todo-real-0.2.0.zip`。

### 2.2 数据路径

1. 发现旧安装：`NOTICEHUB_HOME` / `PET_NOTICEHUB_HOME`，或 `%LOCALAPPDATA%\Programs\notice-hub-*`；解析 `.env` 的 `NOTICEHUB_DATA_DIR` / `QQ_DIGEST_DATA_DIR`，默认 `<install>/data`。
2. 生成快照：`<plugin-data>/readonly-snapshot/`
   - `digest.sqlite3` 与 `source-media/index.sqlite3` 用 SQLite backup API 从只读源连接导出，并做 `PRAGMA integrity_check`。
   - `source-media/*.blob` 逐个复制到临时文件后原子替换。
   - 写 `snapshot.json`（时间、版本、计数、blob 数），不含任务正文或群名。
3. 读取快照：`Store` + `list_task_board` + `enrich_board`，把真实分组规范化为看板数据。
4. 快照 TTL 3 秒；手动刷新强制重建；失败保留上一份快照并在状态中标记 `stale`。

### 2.3 只读约束

- sidecar 的 HTTP 写路径统一返回 `403 {"readOnly": true}`；实际 UI 无法到达，因为宿主白名单没有写端点。
- 页面自检在加载后调用 `tasks.action` 与 `migration.dry-run`，两者都应被宿主拒绝；证据中记录 `actionDenied=true`、`dryRunDenied=true`。
- 迁移页只显示只读计划：`phase=p4a-real-1`、`canRun=false`、待办/媒体计数；不提供执行按钮。

### 2.4 UI

- 蓝色主场看板：头部只读状态、快照时间、刷新；概览 headline/subline/进度；四项统计（待处理/今天/逾期/已完成）。
- 分组：待确认、今天、本周、以后、已完成；卡片显示标题、动作摘要、来源/群、截止时间、紧急/置顶/图片/置信度。
- 迁移页：未启用说明 + 只读计划；空计划占位已隐藏。
- 窗口默认 900×620，适配本机 150% 缩放；在 520px 宽度下统计变 2×2、卡片单列。

### 2.5 宿主改动

- `src-tauri/src/plugin_host.rs` 增加 `/__p4real_report` → `nh-tmp/p4-real-report.json`，用于记录 UI 加载与只读自检事件。
- 其余宿主代码沿用 P3/P4a：清单解析、zip 安装、versions/current、独立 webview、会话令牌、`sidecar.call` 白名单、Job Object 生命周期。

## 3. 证据

### 3.1 真实看板

| 项目 | 值 |
|---|---|
| 旧程序版本 | 1.1.0 |
| 旧库任务总数 | 3 |
| 待确认 candidate | 2 |
| 未完成 open | 1 |
| 已完成 done | 0 |
| 逾期 overdue | 0 |
| 分组 | 待确认 2、本周 1、今天 0、以后 0、已完成 0 |
| 媒体 blob | 0 |

同一时点直接请求旧服务 `/api/tasks` 得到相同 `stats` 和分组计数；插件看板由 sidecar 快照生成，未经过旧服务 HTTP。

### 3.2 只读证明

| 检查 | 结果 |
|---|---|
| 对旧库/媒体索引执行写操作 | 直接 POST `/api/tasks/1` 返回 403 `read-only phase` |
| 宿主白名单写端点 | `tasks.action`、`migration.dry-run` 均返回 `endpoint not allowed` |
| 冻结副本哈希 | 测试前后 `digest.sqlite3` 与 `source-media/index.sqlite3` 的 size/mtime/sha256 完全一致 |
| 旧数据目录新增文件 | 未在旧 `data/` 或安装根目录创建 `readonly-snapshot` |
| 旧 `.env` 令牌 | sidecar 只保留三类非密钥键；旧 web token 未进入 sidecar 日志或插件包 |

> 说明：真实旧库在测试期间仍被旧群务台服务使用，`digest.sqlite3` 的 mtime/哈希可能因旧服务自身活动变化；因此只读证明以冻结副本的前后哈希为准，而不是以运行中的旧库哈希为准。

### 3.3 生命周期

| 场景 | 结果 |
|---|---|
| 打开插件窗口 | sidecar 启动，`/health` 返回 `mode=p4a-real-1`、`readOnly=true`、`sourceReady=true` |
| 关闭插件窗口 | 日志出现 `shutdown requested` / `stopped`，sidecar 进程退出；桌宠继续运行 |
| 强制结束桌宠 | Job Object 关闭，sidecar 无孤儿进程 |
| 重新打开桌宠 | 不重新安装也能启动 0.2.0 sidecar，看板恢复真实数据 |
| 升级保留 | `versions/0.1.0` 保留，`current.json` 指向 0.2.0 |

### 3.4 包与日志卫生

- 插件 zip 115 个条目、702,538 字节；不含 `.sqlite3`、`.blob`、`.env`。
- zip 中不含真实任务标题、群名或旧 web token 值；`QQ_DIGEST_WEB_TOKEN` 仅作为 notice-hub 源码里的键名出现。
- sidecar 日志不含 token、任务标题、群名；只记录启动、快照重建、错误和关闭事件。
- `p4-real-report.json` 只记录阶段、计数、快照时间和拒绝结果，不含任务正文。

### 3.5 构建与测试

| 检查 | 结果 |
|---|---|
| Rust 全量测试 | 47 passed / 0 failed / 4 ignored |
| 前端构建 | 未改动前端宿主；插件 UI 为静态 HTML/CSS/JS，由宿主协议直接提供 |
| sidecar 独立测试 | live + frozen 两轮通过；见 `nh-tmp/p4a-real-1/sidecar-test.json` |
| 宿主集成 | 插件 0.2.0 安装、启动、加载、自检、迁移计划、关窗清理均通过 |

### 3.6 制品哈希

| 制品 | SHA-256 |
|---|---|
| `todo-real-0.2.0.zip` | `563c965634e9cbaab859731187d17231d37b3cea5c9d44554c5802a49f85f20b` |
| `plugin.json` | `239a6abab13f5a80f4d243eeb60656347abb1683c89f38517f8ee926bd3ed615` |
| `noticehub_sidecar.py` | `07b345fcb682f4339b195706318abc78c5400c1bbb3c9080fcc485c0829e1a8e` |
| `ui/index.html` | `0a6c63307ac94ae1272e57a67859110f9b15964df79d9077cbde566516ed83c6` |
| `ui/todo.css` | `10408bd106df3d8f639a26a787dc7e56ad03eb0047d9e9f2981caf8dea3a2e3d` |
| `ui/todo.js` | `b023aa5fa408d602a3467343edd5155668271ead8221ebe506d98e04c5c3c106` |
| `p4-real-report.json` | `bf4aa140a98a7341ad21fb5c957fdf620a5624443f36c7c82f36bbbf6b2f8dd0` |
| `sidecar-test.json` | `7dd5b9b51b086beb7881b53dc58dbe8a030a49be649131117f1388df6e904b5f` |
| `final-board-top.png` | `adc149a532a246bf63a872034541553bb1ca3d25925b4f3b70778ee1052cd45b` |
| `final-board-cards.png` | `0bd36cedc8d61fbdf363ff75614b5909f155725234eda86179f363517be45f72` |
| `ui12-plan.png` | `34e9ca04e57817b6e546bb0d79b4d513753c1d86ea45db41b11dc10e14d952cf` |
| sidecar log | `96528eb1437ebb48c93de37fadb2478d2a31252e4cddc795dfaf7204e570d148` |
| `snapshot.json` | `8a2f77e306134e4521dc3a3dfa212cafa0dca28731bc301964cd1dcae152b1fa` |

证据位置：`desktop-companion/nh-tmp/p4a-real-1/`、`desktop-companion/nh-tmp/p4-real-report.json`、`desktop-companion/nh-tmp/todo-real-0.2.0.zip`。

## 4. 未做与限制

- 本阶段不是完整 notice-hub sidecar：只暴露看板/快照/迁移计划四个端点，没有管理页代理、平台开关、群白名单、扫码、Cookie、备份恢复、推送/公告等 P4b 内容。
- 当前 sidecar 以本机 Python 3.11 运行，`task_source_view` 依赖 Pillow；`runtime/noticehub` 是构建时复制的源码快照，包含当前工作树的本地修复（B-003），不是已提交的发布源。正式发布必须用 PyInstaller one-folder 从已提交的 canonical 源码打包并锁定依赖，不能把这份手抄副本当发布物。
- 没有执行真实迁移、停止旧服务、禁用自启动/看门狗、快照切换或回滚；迁移计划只读且 `canRun=false`。
- 没有实现插件右键菜单/商店 UI；当前通过 `PET_PLUGIN_TODO=1` 测试钩子打开窗口。菜单/商店在后续阶段替换测试钩子。
- sidecar 以当前用户权限运行，宿主无法沙箱；旧 `.env` 只解析非密钥键，但 sidecar 仍能读取本机文件，这是已声明的限制。
- 生产 exe 未替换；当前运行的是调试构建。生产部署仍保持侧栏隐藏版 `952d086...`。

## 5. 下一步

1. **P4a-real-2**：在数据副本上做真实迁移 dry-run：停旧 launcher、禁用自启动/看门狗、备份两个 SQLite 与媒体、校验计数/哈希、原子切换、启动新 sidecar、回滚演练。必须单独确认，不直接动生产数据。
2. **P4b**：`/management/*` 代理、`page.html?mode=plugin`、`js/*`、token 注入、端点白名单、旧管理页跳过 selfcheck/tunnel/pair/calendar/update。
3. **插件菜单/商店 UI**：列表、安装、卸载、打开、未验证标记；用真实菜单替换 `PET_PLUGIN_TODO` 测试钩子。
4. **自动重启与密钥库**：sidecar 退避重启、按插件 DPAPI 密钥、NapCat 附着/自启生命周期、8765/8766 冲突处理。
