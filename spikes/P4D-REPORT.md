# P4d：管理页配置保存与插件更新/回滚

> 日期：2026-11-21
> 阶段：P4d（settings writes + update/rollback）
> 结论：通过。插件升级到 0.5.0：管理页可保存非密钥配置到插件数据目录，密钥/模型/推送/Cookie 等仍拒绝；商店支持从 0.4.0 更新到 0.5.0，并可从当前版本回滚到上一版本。实测更新后 `current.json=0.5.0`、`previous.json=0.4.0`，旧迁移数据保留；回滚会交换 current/previous，不合并数据。

## 1. 范围

本阶段交付两件事：

1. **管理页写能力（非密钥配置）**
   - 允许保存平台开关、群白名单、扫描间隔、微信群别名、提醒/静默/浮球/回溯等非密钥偏好。
   - 保存到插件数据目录 `data/config/settings.json`，不写旧群务台 `.env`。
   - 明确 `collector=legacy`：配置只落盘，采集/推送仍由旧群务台负责，插件版尚未接管采集。
   - 密钥、模型 key、推送 token、学习通 Cookie、NapCat 路径等仍拒绝。
   - 待办任务写操作仍保持 403 read-only。
2. **更新/回滚**
   - 安装新版本时把旧 `current.json` 写入 `previous.json`。
   - 商店在 catalog 版本与当前版本不同时显示「更新到 v…」。
   - 已安装卡片在 `previous.json` 指向的版本仍存在时显示「回滚到 v…」。
   - 回滚前停 sidecar/关插件窗口；回滚交换 current/previous，不合并数据。

## 2. 实现

### 2.1 Sidecar 配置写入

- `SETTING_TYPES` 白名单：
  - bool：`dingtalk_enabled`、`wechat_enabled`、`chaoxing_enabled`、`lab_rules`、`deadline_reminders_enabled`、`floatball_enabled`、`community_telemetry`、`catchup_enabled`
  - list：`dingtalk_group_whitelist`、`wechat_group_whitelist`、`chaoxing_group_whitelist`
  - dict：`wechat_group_aliases`
  - int：`wechat_scan_interval_seconds`（30–86400）、`catchup_hours`（1–8760）
  - text/time/quiet/provider：`wechat_dir`、`deadline_morning`、`quiet_hours`、`tunnel_provider`
- `GET /api/settings`：默认值来自旧 `.env` 非密钥配置，再合并 `config/settings.json`；返回 `readOnly=false`、`configWritable=true`、`collector=legacy`、`note`。
- `POST /api/settings`：只接受白名单键；类型/范围校验；原子写 `config/settings.json`；返回完整设置和 `saved` 列表。
- 密钥/未知键返回 400，例如 `llm_api_key`。
- `management_status`、`/api/meta` 使用合并后的设置。
- 页面 badge 改为「插件版 · 配置可保存」。
- `POST /api/tasks/*` 仍 403 read-only。

### 2.2 宿主版本链

- `plugin_registry.rs`
  - `previous.json`：安装新版本时保存旧 `Current`；同版本重装保留已有 previous（若版本目录存在）。
  - `PluginView.previousVersion`：仅当 previous 对应版本目录存在时返回。
  - `rollback_at()`：读 current/previous，校验目标版本目录和清单，交换 current/previous，返回目标 `InstalledPlugin`。
  - 卸载同时删除 `previous.json`。
- `plugin_host.rs`
  - `plugin_rollback` 命令：先 `prepare_replacement`（停 sidecar、关窗、清理会话），再回滚。
  - 安装/卸载/回滚统一走替换前清理。
- `plugin_store.rs`：官方目录更新为 0.5.0，内嵌包换为 `todo-real-0.5.0.zip`；权限文案改为「管理页（配置可保存）」。
- 前端：
  - `PluginInfo.previousVersion`，`pluginApi.rollback()`。
  - 已安装卡片：`回滚到 v…` 二次确认；说明上一版本仍在本机、切换不合并数据。
  - 商店卡片：当前版本 ≠ catalog 版本时显示「当前 vX / 更新到 vY」；相同则「已安装 / 打开」。

## 3. 验证

### 3.1 管理页配置保存

`nh-tmp/p4b/sidecar-http/sidecar-http-test.json`：

| 检查 | 结果 |
|---|---|
| GET `/api/settings` | 200，`readOnly=false`、`configWritable=true` |
| POST `{dingtalk_enabled:true, dingtalk_group_whitelist:["10001"]}` | 200，`saved` 两项 |
| 再 GET `/api/settings` | `dingtalk_enabled=true`，白名单 `["10001"]` |
| 写入文件 | `data/config/settings.json` |
| POST `{llm_api_key:"x"}` | 400，`插件版暂不支持修改 llm_api_key` |
| POST `/api/tasks/1` | 403 `read-only phase` |
| 页面 badge | 「插件版 · 配置可保存」 |

### 3.2 更新

| 步骤 | 结果 |
|---|---|
| 安装 0.3.0（本地） | current=0.3.0，previous=0.4.0 |
| 商店显示 | 当前 v0.3.0 / 回滚到 v0.4.0 |
| 回滚到 0.4.0 | current=0.4.0，previous=0.3.0 |
| 官方目录 0.5.0 | 商店显示「当前 v0.4.0 / 更新到 v0.5.0」 |
| 更新到 0.5.0 | current=0.5.0/source official/sha256 `a065827c…`，previous=0.4.0 |
| 数据 | `data/migration/` 仍存在；看板 sidecar 重建 4 条真实待办快照 |

### 3.3 回滚

- 0.3.0→0.4.0 通过商店 UI 回滚成功；current/previous 交换。
- 0.4.0→0.5.0 更新后 previous 为 0.4.0；已安装卡片显示「回滚到 v0.4.0」。
- 回滚前 sidecar/窗口被停止/关闭；回滚后没有孤儿进程。
- 回滚不合并数据；`data/` 未变化。

### 3.4 构建与测试

| 检查 | 结果 |
|---|---|
| Rust 全量测试 | 50 passed / 0 failed / 4 ignored |
| 前端测试 | 129 passed / 129（18 文件） |
| 前端构建 | `tsc --noEmit && vite build` 通过 |
| 回滚单测 | 0.1.0→0.2.0 后 previous=0.1.0，回滚交换，再回滚回 0.2.0 |
| 商店 UI 测试 | 回滚二次确认、当前版本≠目录版本时更新按钮 |
| 管理页写测试 | 允许项持久化、密钥拒绝、任务写仍 403 |

### 3.5 制品哈希

| 制品 | SHA-256 |
|---|---|
| `todo-real-0.5.0.zip` | `a065827cfb019fdc3bfecb3baa31b59c6d3617baa4c92107062a1dde35781c6b` |
| `plugin_store.rs` | `c7f33a4f2eb9658d11f0295464282950350d22215729950ab98a14ff9011e507` |
| `plugin_registry.rs` | `b1ef0822227489ee15e6305f60da95a76d1c297c169c4c12bd478943bebf3be1` |
| `plugin_host.rs` | `9a6c489b2505e6eef1e2013c0917c051b9b2bab426d0d6d0e80aa61dce6553b7` |
| `commands.rs` | `e342290bb764e294101d6a25954e0104c5abd30ea0ffeceb634c70363c59acc9` |
| `surface.rs` | `4f8b7cf199f17b0441845362e4cee75a818088b8636edb6a65b4ea08d74f4fa4` |
| `build.rs` | `ef5b61984d75a437b00fbea625f838da951840f9008c20d0890e4cb96599dc66` |
| `capabilities/default.json` | `a3a615b62d1a033321d219283d3d2022da68ef188a558e143d7db930a85f476a` |
| `PluginStoreView.tsx` | `a7aa30ac5d4a7a8fdc570ce9ae2bcad7e617db80acc4abd9bd7be06edfea825a` |
| `pluginApi.ts` | `faeba495a4e4779122f377693add2675890966154580408b2c32631d6accae1a` |
| `RightClickMenu.tsx` | `3746178014bc6653c35f7280d1228c04cd76fafbb3e456f81d749c14e1342904` |
| `store-050-installed.png` | `77ef35ee8b746e47dab0adb7c826bfc6eb3f2cfbf049576d1a6a8840539124c5` |
| `store-050-catalog.png` | `25c8a472748c10f01ce98e1fd4f24546342b9d2cc8ee44ccea43ec5ff18c3829` |
| `store-after-rollback.png` | `44b6dd9f04bc7bdd435c1f7c64b9534e55cd2fe5b5375070da7c60e8f55ba1c1` |
| `management-config-writable.png` | `55bfccee22540a40267feb17bd1f1482e4a5afce1cb1bbb85ab08a8911ab4f18` |
| `sidecar-http-test.json` | `dbeaa25fadf446559f589ccd1f5b717a72bb503f842478f39b379cf135264175` |
| `p4d-test4.log` | `fb9a44d726aa4e5d29017159d84249a92770f6268cc97e848b37d9e7dc676a64` |
| `p4d-frontend-test.log` | `61d254fa5f0735c00b9c5b5c5a762ec4fc39ce7e879159c5d616aba6dcb505d6` |
| `p4d-frontend-build3.log` | `9575057d6c7ca677e59deffe972c769eb044fbf34e8e2688cea04cae7e4d6579` |
| current.json（测试时） | `2bdf845b7f0b4a5ef1c857fd8b3330c4c157ba1d5f6d8146b6a638fce8e2e034` |
| previous.json（测试时） | `e281f037d4464a581ff33fdbba7593f52764a67221f49c3fe0c86a9d6711d3b5` |

## 4. 限制与未做

- 配置保存只落盘，**不启动/停止采集器**；`collector=legacy`，平台开关不会改变旧服务行为。真正接管采集必须等生产迁移 gate。
- 任务写操作仍是只读；模型密钥、推送 token、学习通 Cookie、NapCat 路径仍拒绝。
- 回滚只保留一个 previous 版本，没有多版本历史；回滚不合并数据。
- 本地 zip 仍是路径输入；GitHub/远程目录、删除插件数据选项未做。
- 生产 exe 未替换；当前运行调试构建。

## 5. 下一步

1. 真实迁移 gate：确认后停旧服务、恢复自启动/看门狗、切换生产数据目录；失败回滚到旧快照，不合并。
2. sidecar 自动退避重启、按插件 DPAPI 密钥库、NapCat 生命周期、8765/8766 冲突。
3. 采集器接管：迁移后让插件 sidecar 真正运行平台采集/推送，而不是只保存配置。
4. 更新源：GitHub/远程目录、包签名/哈希校验与多版本策略。
