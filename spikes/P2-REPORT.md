# P2 Sidecar Integration Report

日期：2026-11-20
范围：主程序 sidecar 注册、Job Object 监督、健康检查、stdin token、hello sidecar 与 hello 插件联动。
状态：P2 核心通过；通用 sidecar 注册表、自动退避重启、每插件密钥库、NapCat 生命周期仍属后续。

## 构建

```text
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build.bat
Finished dev profile ... in 12.91s
```

- 新增 `plugin_sidecar.rs`：Job Object `KILL_ON_JOB_CLOSE`、子进程、stdin token、健康检查、状态、停止。
- 新增 `sidecars/hello_sidecar.py`：只绑定 `127.0.0.1`，从 stdin 读 token，`/health` 校验 `X-Token`。
- `plugin_host::open_plugin_window` 在打开 hello 窗口前启动 sidecar。
- `plugin_rpc` 新增 `sidecar.status`、`sidecar.health`，只转发调用者自己的 sidecar。
- hello 窗口关闭或宿主退出时停止 sidecar；宿主被强杀时由 Job Object 清理。

## 验证结果

| 检查 | 结果 |
|---|---|
| hello sidecar 启动 | `running=true`，pid 52980，端口 59257 |
| 宿主持有 token、页面不接触 token | 页面只调 `plugin_rpc('sidecar.health')`，返回 `{ok:true, token_ok:true}` |
| 错误令牌调用 `plugin_rpc` | 被拒 |
| 插件窗口 `quit_app` / `get_app_config` | 被 ACL 拒绝 |
| 外部导航 | 被拦 |
| 宿主强杀 | sidecar pid 64844 消失 |
| 关闭 hello 窗口 | sidecar 日志出现 `shutdown requested` / `stopped`，进程消失 |

证据：

- `desktop-companion/nh-tmp/p2-hello-report.json`，SHA-256 `fbbefd4f276fe4231d2ca518357161be2db99c3b6def7e3761ecda48e46daa2b`
- `desktop-companion/nh-tmp/hello-sidecar.log`，SHA-256 `8d3f96f994d6a6bd5ddedb11b2202f6336f84e231e9ea20222719980905b0d4c`

## 测试

- `cargo test --manifest-path src-tauri/Cargo.toml`：45 passed、0 failed、4 ignored。
- 前端 124 passed、Vite 构建通过（P1 已跑，P2 未改前端）。

## 未完成

- **通用注册表**：目前只硬编码 hello；插件清单驱动的 sidecar 注册、端口/参数/健康定义在 P3。
- **自动退避重启**：P0 stub 验证过重启循环；主程序目前只在打开窗口时确保 sidecar，崩溃后不会自动重启。
- **每插件密钥库**：仍用宿主已有 DPAPI 原语；按 pluginId 命名空间的插件密钥库未接。
- **NapCat 生命周期**：未接附着/自有进程、退出收尾和 8765/8766 冲突处理。
- **安装器/管理页/真实数据迁移**：未做。

## 下一步

1. P3：`plugin.json` 清单、本地 zip 安装器、版本目录/current 指针、sidecar 注册与参数占位符。
2. 在清单里声明 hello sidecar，替换硬编码。
3. P4a：待办 sidecar、看板、迁移向导；P4b：旧管理页代理。
