# P4a-real-2：真实数据迁移演练（只读复制）

> 日期：2026-11-21
> 阶段：P4a-real-2（dry-run）
> 结论：通过。待办插件 0.3.0 在真实群务台数据副本上完成迁移演练：预检、快照、生成迁移副本、校验计数/媒体、沙箱 sidecar 读取迁移副本、回滚到 baseline、新数据保留但不合并。旧群务台服务和旧库未被停止或修改；生产数据未迁移。

## 1. 边界

本阶段只做**数据副本上的 dry-run**，不执行生产迁移：

- 不停止旧群务台（8766 仍在监听），不禁用自启动/看门狗，不改旧安装目录。
- 旧库和媒体索引用只读连接读取；所有写入都在插件数据目录。
- `stop_old`、`disable_autostart`、`cutover` 到生产数据目录等步骤**未执行**；这些属于真实迁移 gate，需要单独确认、提权和回滚预案。
- 迁移副本只用于验证，不被插件看板设为活动数据；演练结束后 `current.json` 指向 `baseline`。
- 插件包仍不含用户数据；旧 `.env` 只解析非密钥配置，token/Cookie/模型密钥不读取、不复制。

## 2. 实现

### 2.1 插件 0.3.0

- 清单：`com.desktopcompanion.todo` v0.3.0，窗口 `board` 900×620。
- 新增端点：
  - `migration.preflight` → `GET /api/migration/preflight`
  - `migration.run` → `POST /api/migration/run`
  - `migration.rollback` → `POST /api/migration/rollback`
  - `migration.status` → `GET /api/migration/status`
- 保留 `tasks.list`、`snapshot.refresh`、`snapshot.info`；不声明 `tasks.action`。
- 代码拆分：
  - `bin/legacy_io.py`：旧安装发现、非密钥配置过滤、只读 SQLite backup、媒体复制、签名。
  - `bin/migration.py`：预检、快照、staging、校验、探针、沙箱 sidecar、回滚。
  - `bin/noticehub_sidecar.py`：原有看板 + 迁移端点；迁移并发用进程内锁，重复请求返回 409。
- UI：迁移页从「未启用」改为演练面板，含预检、开始演练、回滚、查看状态；结果表显示旧/迁移计数、最大 ID、媒体、旧库未变、新数据保留、合并状态。

### 2.2 迁移状态机（dry-run）

| 步骤 | 动作 | 本阶段结果 |
|---|---|---|
| preflight | 只读检查旧库、媒体、磁盘、8766 | 通过；8766 监听中 |
| snapshot | 旧库/媒体 → `migration/runs/<id>/baseline/data`，非密钥配置 → `baseline/config` | 通过 |
| stage | `baseline` → `migrated`；在 `migrated` 写入 `plugin_migration_probe` 标记 | 通过 |
| verify | 计数、最大 ID、状态计数、blob 数、抽样哈希 | 通过 |
| start_new | 用沙箱 sidecar 读取 `migrated`，查询 `/api/tasks` | 通过 |
| rollback | `current.json` 指回 `baseline`；用沙箱 sidecar 读 `baseline` | 通过 |
| legacy_check | 旧库/媒体索引前后签名 | 未变 |

探针表 `plugin_migration_probe` 只存在于 `migrated`，`baseline` 没有；回滚后 `migrated` 仍保留该标记，证明“回滚不合并、新数据不丢失”。

### 2.3 沙箱 sidecar

每次 `start_new` / `rollback` 都用当前插件的 `noticehub_sidecar.py` 启动一个临时 sidecar：

- 临时目录写入 `NOTICEHUB_DATA_DIR=<baseline 或 migrated>`；
- 随机端口、随机 token、独立插件数据目录；
- 查询 `/health`、`/api/tasks`，核对 stats 和分组计数；
- 完成后 `shutdown`，无残留进程。

## 3. 验证结果

### 3.1 真实数据

演练时旧库为 4 条待办（比 P4a-real-1 的 3 条多 1 条，旧服务在两次阶段之间新增了数据）：

| 项目 | 值 |
|---|---|
| 待办总数 | 4 |
| candidate | 2 |
| open | 2 |
| done | 0 |
| 最大 ID | 11 |
| 媒体 blob | 0 |
| 分组 | 待确认 2、本周 1、以后 1 |

### 3.2 预检

| 项目 | 值 |
|---|---|
| 可运行 | 是 |
| 旧程序版本 | 1.1.0 |
| 磁盘可用 | 11.6 GB |
| 预计需要 | 10.5 MB |
| 旧服务 8766 | 监听中（演练不停止它） |
| 写端点 | `POST /api/tasks/1` 返回 403 `read-only phase` |

### 3.3 演练

| 检查 | 结果 |
|---|---|
| baseline 待办 | 4 / 最大 ID 11 / candidate 2 / open 2 |
| migrated 待办 | 4 / 最大 ID 11 / candidate 2 / open 2 |
| 计数一致 | 是 |
| 最大 ID 一致 | 是 |
| 媒体数/抽样哈希 | 0 / 0，一致 |
| 旧库未变 | 是 |
| migrated 探针 | `20261121-122916-40d9cc` |
| baseline 探针 | 无 |
| 沙箱看板（migrated） | 4 条，候选 2、本周 1、以后 1 |
| 沙箱看板（baseline） | 4 条，候选 2、本周 1、以后 1 |
| 活动数据（回滚后） | baseline（旧快照） |
| 新数据保留 | 是 |
| 合并 | 否 |

### 3.4 冻结副本只读证明

单独用冻结副本跑 HTTP 流程（预检 → run → rollback），源文件前后签名：

| 文件 | 结果 |
|---|---|
| `digest.sqlite3` | size 225280、mtime、sha256 `9a40f950…` 前后一致 |
| `source-media/index.sqlite3` | size 61440、mtime、sha256 `2709ee39…` 前后一致 |

完整结果见 `nh-tmp/p4a-real-2/sidecar-http/sidecar-http-test.json`。

### 3.5 UI 证据

`p4-real-2-report.json` 事件序列：

`loaded` → `self_check` → `migration_preflight` → `migration_run` → `migration_rollback`

- `self_check`：`tasks.action` 与 `migration.plan` 都被拒绝（`endpoint not allowed`）。
- `migration_preflight`：`canRun=true`，counts 4/11，blobs 0，8766 监听。
- `migration_run`：`state=passed`、`checks.active=baseline`、`legacyUnchanged=true`、`merged=false`。
- `migration_rollback`：`active=baseline`、`rolledBack=true`。

### 3.6 构建与测试

| 检查 | 结果 |
|---|---|
| Rust 全量测试 | 47 passed / 0 failed / 4 ignored |
| Python 编译 | `py_compile` 通过 |
| sidecar HTTP 迁移测试 | 通过（冻结副本） |
| 宿主集成 | 0.3.0 安装、打开、预检、演练、回滚、关窗均通过 |
| 版本保留 | `versions/0.1.0`、`0.2.0`、`0.3.0` |

### 3.7 制品哈希

| 制品 | SHA-256 |
|---|---|
| `todo-real-0.3.0.zip` | `e1846304d0650492d15c440533cb05f9371417c00102f4a9fd4c0e52dd999391` |
| `plugin.json` | `1ee93064c940435b99ecaa7f7196f0634af7cf6f12aca4dcc581e0895e646c87` |
| `noticehub_sidecar.py` | `9525b36f6fb9f4a5e9561a769c9e9d21226b644bd41171eae3b50f74283c663a` |
| `legacy_io.py` | `337903635317cb885f1bda63ad331e5f36d76d8efea6c2dda12b03ecfd5a8020` |
| `migration.py` | `2569f509b67d19bf8e96e58a12bca039bd970be13a009d507ade396995f7735b` |
| `ui/index.html` | `67d35b182ac63e839868451ef551026bda63ebe8263bdabf075e5b2ed99af60a` |
| `ui/todo.css` | `ad6fa8c02672f18fb2608a588d6ee28b9f880f1b48a333fec92567c6bb27648e` |
| `ui/todo.js` | `727872a85b80058bdfc4b198f44b0153eb95c3a044a7ff7b5355a58ddb45c950` |
| `p4-real-2-report.json` | `d14195d0442fd6315524a11dc630e26611366af112e18db9c47981f5fed3fa21` |
| `sidecar-http-test.json` | `94a8622623ff29c1aab63b27ae3d23eec37e7e5854f43850b0c2d2370e4444a0` |
| `migration-test.json` | `495d577cc18f97225450632f43115e5a7cc9dc447ba9c64a6df82d20298b925d` |
| `ui-run-result-fixed2.png` | `a93faefb88216f05af6f6c71341a73aeba55d86bfe1fc55102334e1e77d7a689` |
| `ui-run-result-fixed.png` | `079d408e2bd0e43e54d7a8e9b8571a35cdfa80170dcfb934a87e9c106e0a69d5` |
| `ui-current.png` | `68a9ecc8d80f6201d75d0e564d11577d219dd48731583090010277f9db7b17c5` |
| `migration.json`（最近 run） | `229f8cfa22db7613f0109b845e5b88fde6f632077332fd48649e2cdd0efb09b3` |
| `migration/current.json` | `aa2b9bc19f85e62e5bbb4a07f8930dcefea055b40167cafb6a6966c115d4a94b` |
| sidecar log | `e92c8ea82d2e27009b56fa525597a96da2f55b93169f6c790b76cc51d497206d` |

证据位置：`desktop-companion/nh-tmp/p4a-real-2/`、`desktop-companion/nh-tmp/p4-real-2-report.json`、`desktop-companion/nh-tmp/todo-real-0.3.0.zip`。

## 4. 未做与限制

- 未执行真实迁移：没有停止旧群务台、禁用自启动/看门狗、切换生产数据目录或让插件看板读取 migrated；这些仍是后续 gate。
- 未在旧服务停止状态下演练 `stop_old`；真实迁移的停止/恢复、提权、计划任务与看门狗恢复未验证。
- 插件仍是待办看板 + 迁移演练，不包含 P4b 管理页代理、平台开关、扫码、Cookie、备份恢复、推送/公告。
- 沙箱 sidecar 依赖本机 Python 3.11 + Pillow；`runtime/noticehub` 是构建时源码快照，包含当前工作树未提交的本地修复（B-003）。正式发布必须用 PyInstaller 从已提交源码打包。
- 生产 exe 未替换；当前运行调试构建。

## 5. 下一步

1. **P4b**：旧管理页 `/management/*` 代理、`page.html?mode=plugin`、`js/*`、token 注入、端点白名单，以及跳过 selfcheck/tunnel/pair/calendar/update。
2. **插件菜单/商店 UI**：列表、安装、卸载、打开、未验证标记；替换 `PET_PLUGIN_TODO` 测试钩子。
3. **真实迁移 gate**：在用户明确确认后，停止旧服务、恢复自启动/看门狗、切换生产数据目录；失败回滚到旧快照，不合并。
4. **sidecar 运行化**：自动退避重启、按插件 DPAPI 密钥库、NapCat 附着/自启生命周期、8765/8766 冲突处理。
