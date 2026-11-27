# P0 Spike Report

日期：2026-11-20
范围：三个 P0 spike，独立于正在运行的桌宠；只使用合成数据；没有修改生产代码。
结论：三个机制都通过；主程序集成和真实数据迁移仍未验证，不能据此宣称生产可用。

## 结果

| Spike | 检查 | 结果 | 证据 |
|---|---|---|---|
| P0-1 隔离 | 独立 webview 加载 `http://plugin.localhost`；会话令牌注入 | 通过 | `spike-report.json` |
| P0-1 隔离 | 正确令牌调用 `plugin_rpc` | 通过 | `plugin_rpc_valid.ok = true` |
| P0-1 隔离 | 错误令牌调用 `plugin_rpc` | 被拒 | `invalid session token` |
| P0-1 隔离 | 插件窗口调用 `quit_app` | 被拒 | `quit_app not allowed on window "plugin-6f1c2a9b4d7e-spike"` |
| P0-1 隔离 | 插件窗口调用 `get_app_config` | 被拒 | `get_app_config not allowed ...` |
| P0-1 隔离 | 导航到外部 URL | 被拦 | 页面仍为 `http://plugin.localhost/index.html` |
| P0-2 sidecar | 宿主被强杀后子进程 | 消失 | `child_before=true, child_after=false` |
| P0-2 sidecar | stdin 优雅关闭 | 退出码 0，无子进程 | `exit_code=0, child_after=false` |
| P0-2 sidecar | 子进程崩溃后重启 | 连续 3 次尝试 | `attempts=3` |
| P0-3 备份 | 两个 WAL SQLite 在线备份 | 通过 | `integrity_main=ok, integrity_media=ok` |
| P0-3 备份 | 写入进行中的一致性快照 | 通过 | 源 1908 条/备份 1518 条，备份是中间一致快照 |
| P0-3 备份 | 50 个 blob + 50 个文件哈希 | 全部一致 | `blob_matches=50, file_matches=50` |

## 证据与哈希

| 文件 | SHA-256 |
|---|---|
| `desktop-companion/spikes/plugin-isolation/spike-report.json` | `63a51180d9b377b1be5e2c7dc9ed713cb3a35f059319468563d0c8fc9c9aab73` |
| `desktop-companion/spikes/sidecar-lifecycle/sidecar-results.json` | `2aaa54f99fa751054f0bbf412ec36b648d3db5632f86145fe8f9673b5047ad9e` |
| `desktop-companion/spikes/sidecar-lifecycle/sidecar-report.json` | `ba454f8fe65d7d107b659b53462c16ef78d8075f228dc0b2a4f96a7d5ce60e4a` |
| `desktop-companion/spikes/sqlite-backup/backup-report.json` | `911da7201a473baf3dd91392d21545441f409ff849124993d889ed73c2e35090` |

复现命令：

```text
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build-plugin-spike.bat
start desktop-companion/spikes/plugin-isolation/src-tauri/target/debug/plugin-isolation-spike.exe
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build-sidecar-spike.bat
powershell -NoProfile -ExecutionPolicy Bypass -File desktop-companion/spikes/sidecar-lifecycle/run-tests.ps1
python -I desktop-companion/spikes/sqlite-backup/backup_spike.py
```

## 未覆盖与集成缺口

- **隔离 spike 是独立最小 Tauri 应用**，不是主桌宠。主程序有 31 个命令和现有 `default.json`；把 AppManifest、`permissions/app.toml`、`capabilities/plugins.json` 接进主程序，并确认 pet/panel/coach/settings 的命令不被误拒，仍需 P1 验证。
- **管理页代理未测**：`/management/*` 路径映射、`js/*`、`/api/meta`、token 注入和 `pair.js` 跳过只在设计里定义，没有在 spike 中跑。
- **sidecar 是 Python stub**：真实 notice-hub sidecar 的启动时间、健康端点、stdin token、NapCat 附着/自有进程、退出收尾和 8765/8766 冲突未测；Job Object 尚未接入主程序。
- **备份使用合成 schema**：不是 notice-hub 的真实两个库和 165 MB 数据；真实 WAL、媒体索引、磁盘不足、旧服务拒绝退出、端口冲突和回滚未测。
- **没有真实第三方插件**：P0-1 只验证 ACL/令牌/导航，未验证 plugin 包安装、签名/哈希、设置 UI。

## 下一步

1. P1 把 AppManifest/ACL、协议注册、`plugin_rpc`/会话令牌接进主程序，先做一个本地 hello-world 插件窗口。
2. 用真实 notice-hub 数据副本做 P0-3 的 dry-run；在此之前不迁移正式数据。
3. P2/P3 把 sidecar 监督和本地安装器落到主程序；P4a 再做待办看板与迁移向导。
