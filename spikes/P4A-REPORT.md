# P4a Todo Plugin Vertical Slice Report

日期：2026-11-20
范围：待办插件清单、清单驱动 sidecar、看板、任务操作、迁移计划/演练的端到端切片。
状态：垂直切片通过；真实群务台 sidecar、真实数据迁移和 P4b 管理页尚未接入。

## 构建与安装

```text
todo-plugin-0.1.0.zip  6346 bytes
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build.bat
Finished dev profile ... in 30.12s
```

- `plugin.json` 声明 `com.desktopcompanion.todo`、窗口 `board`、sidecar `bin/todo_sidecar.py` 和 4 个端点。
- `plugin_sidecar::call` 按清单端点白名单转发：`tasks.list`、`tasks.action`、`migration.plan`、`migration.dry-run`。
- 看板 UI 通过 `plugin_rpc('sidecar.call')` 取数；页面不接触 sidecar token。
- 迁移页只读合成计划并演练，不读写真实群务台。

## 验证结果

| 检查 | 结果 |
|---|---|
| 安装 | `com.desktopcompanion.todo` 0.1.0，versions/current 正常 |
| 看板加载 | 3 条合成待办；待处理 2、已完成 1、逾期 1 |
| 标记完成 | 第 2 条从 open 变 done；统计变为待处理 1、已完成 2 |
| 迁移计划 | 返回源“合成旧库”、tasks 3、media 0、canRun true |
| 演练迁移 | 返回 `ok:true`、tasks 3、media 0，明确“不读取或写入真实群务台” |
| 关闭窗口 | sidecar 日志 `shutdown requested` / `stopped`，进程消失 |
| 端点白名单 | 只允许清单中的 4 个端点；未知端点拒绝 |

证据：

| 文件 | SHA-256 |
|---|---|
| `desktop-companion/nh-tmp/p4-todo-report.json` | `5717f0ac0013aa4768c44d1544407e41efb717bd6df9d5776f63d57f02f1b221` |
| `desktop-companion/nh-tmp/todo-plugin-0.1.0.zip` | `fa310ae5b66fff4504f10608c38b6b8b174548ea3210beb5ee7daf49c60d025f` |
| `desktop-companion/nh-tmp/p4-todo-current.json` | `cc83bce76fd7b52d5bca369d08bd84a97b8a893327704ef596363de46024551a` |
| `desktop-companion/nh-tmp/p4-todo-plugin.json` | `881a009c2ee7a0eea581e860860a91fff60d73c3c5ed719a74ec5b63242fa5f3` |
| `desktop-companion/nh-tmp/p4-todo-sidecar.log` | `633f0d412b48959e368fe8d3996be50b2fccb34918ed5000e0eb605b0ceaaf12` |

测试：

- `cargo test --manifest-path src-tauri/Cargo.toml`：47 passed、0 failed、4 ignored。
- 前端 124 passed、Vite 构建通过（P1 已跑；P4a 未改前端）。
- 测试安装已从 AppData 清理；生产 exe 未替换。

## 未完成

- **真实群务台 sidecar**：当前是合成 Python sidecar；notice-hub 的 API-only 打包、8765/8766、token、NapCat 生命周期未接。
- **真实迁移**：没有读取 `.env`、停旧 launcher、备份两个 SQLite/媒体、计数校验和回滚；P0-3 的备份机制尚未用于真实副本。
- **P4b 管理页**：平台开关、白名单、扫码、备份、日志、模型等旧管理页代理未做。
- **插件菜单/商店 UI**：还没有从设置页安装/卸载/打开待办插件；测试用 env 安装和打开。
- **更新/回滚、自动重启、每插件密钥库**：未做。

## 下一步

1. 把 `notice-hub-source` 打成 API-only sidecar，接真实 `/api/tasks` 和迁移模块。
2. P4b：`/management/*` 代理、端点白名单、旧页面 `mode=plugin`。
3. 设置页插件列表/安装/卸载入口，替换 env 测试钩子。
