# P3 Manifest & Local Installer Report

日期：2026-11-20
范围：插件清单、本地 zip 安装、版本目录/current 指针、清单驱动 UI 与 sidecar。
状态：P3 核心通过；插件菜单/商店 UI、更新/回滚、卸载 UI、自动重启、每插件密钥库和 NapCat 生命周期仍属后续。

## 构建

```text
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build.bat
Finished dev profile ... in 17.53s
```

- 新增 `plugin_registry.rs`：清单解析/校验、zip 路径检查、staging、`versions/<version>`、`current.json`、list/resolve/uninstall。
- `plugin_host` 改为从清单读取窗口、entry、sidecar；协议按 `/<pluginId>/<windowId>/<entry.ui>` 从安装目录提供 UI。
- `plugin_sidecar` 改为通用 `SidecarSpec`：命令、参数占位符、健康路径、数据/日志目录。
- 新增命令 `plugin_install_local`、`plugin_list`、`plugin_uninstall`，仅 host capability 放行。

## 验证结果

| 检查 | 结果 |
|---|---|
| 安装 `hello-plugin-0.1.0.zip` | 成功，`com.desktopcompanion.hello` 0.1.0 |
| 版本目录 | `plugins/com.desktopcompanion.hello/versions/0.1.0/` |
| current 指针 | version `0.1.0`、source `local`、zip SHA-256 |
| UI 来源 | `http://plugin.localhost/com.desktopcompanion.hello/hello/ui/index.html`，来自安装目录 |
| `plugin.info` | 返回 id/name/version/source/entry/windowIds/hasSidecar |
| 清单驱动 sidecar | 从 `bin/hello_sidecar.py` 启动，pid 58916，端口 50062 |
| `sidecar.health` | `{ok:true, token_ok:true}` |
| 关闭插件窗口 | sidecar 日志 `shutdown requested` / `stopped`，进程消失 |
| 错误令牌/quit_app/get_app_config | 仍被拒；导航守卫仍生效 |
| 路径穿越 zip | 单测拒绝 |
| 安装/列表/卸载 | 单测通过 |

证据：

| 文件 | SHA-256 |
|---|---|
| `desktop-companion/nh-tmp/p3-hello-report.json` | `d9727f64d87683266b91d4812fc76d29e7c8198eb33d952daad56a4c4c7f7ac4` |
| `desktop-companion/nh-tmp/hello-plugin-0.1.0.zip` | `17f14ddecee235151cc7b20d7788398ed6237494f1e23d79815d75a4684ef39c` |
| `desktop-companion/nh-tmp/p3-installed-current.json` | `e46bfca52e4a23b1f0ff1ae487e90dd13f24f77932bd607a5545d911506ce8bb` |
| `desktop-companion/nh-tmp/p3-installed-plugin.json` | `2d167c2954bafc7f2b32c3cc505b58ec3db5ac3aef735bee449c5331c33ddb5a` |
| `desktop-companion/nh-tmp/p3-sidecar.log` | `f01ec5102ff4d51fedd3bc448e77518d5440d9cf56b401c15088f36db84eae36` |

测试：

- `cargo test --manifest-path src-tauri/Cargo.toml`：47 passed、0 failed、4 ignored。
- 前端 124 passed、Vite 构建通过（P1 已跑；P3 未改前端）。

清理：测试安装已从 AppData 移除，证据副本保留在 `nh-tmp`；生产 exe 未替换。

## 未完成

- **插件菜单/商店 UI**：还没有列出已安装插件、安装/卸载按钮和未验证标记；P4 之后接入设置页。
- **更新/回滚**：只保留版本目录，未实现 current 指针切换 UI、失败回退和保留上一版策略的完整流程。
- **卸载 UI**：命令存在，但没有入口；测试用单测和文件清理。
- **自动重启**：sidecar 崩溃后仍只在打开窗口时重启；退避监控未接。
- **每插件密钥库**：未接。
- **NapCat 生命周期**：未接。
- **管理页/真实数据迁移**：未做。

## 下一步

1. P4a：待办 sidecar、看板、迁移向导；把 todo 作为正式清单插件。
2. P4b：旧管理页代理与端点白名单。
3. P3 收尾：设置页插件列表/安装/卸载、current 指针更新与回滚。
