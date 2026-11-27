# P1 Host Integration Report

日期：2026-11-20
范围：把 P0 验证过的独立插件窗口、AppManifest ACL、自定义协议、会话令牌和 `plugin_rpc` 接进主桌宠；验证现有桌宠命令没有被误伤。
状态：P1 主机集成通过；sidecar 监督、插件清单/安装器和待办迁移仍属于后续阶段。

## 构建

```text
MSYS_NO_PATHCONV=1 cmd.exe /c desktop-companion/nh-tmp/build.bat
Finished dev profile ... in 55.55s
```

- `build.rs` 用 `AppManifest` 为主程序 33 个命令生成 `allow-*` 权限。
- `capabilities/default.json` 为 pet/panel/coach/settings 显式放行现有命令。
- `capabilities/plugins.json` 只给 `plugin-*` 窗口 `allow-plugin-rpc`。
- `lib.rs` 用 `register_uri_scheme_protocol("plugin", ...)` 注册协议；hello 窗口 label 为 `plugin-2cf24dba5fb0-hello`。

## Tests

- `cargo test --manifest-path src-tauri/Cargo.toml`：45 passed、0 failed、4 ignored。
- `npm --prefix desktop-companion test`：124 passed。
- `npm --prefix desktop-companion run build`：失败 0，Vite 构建成功。

## hello 插件窗口

| 检查 | 结果 |
|---|---|
| `http://plugin.localhost/hello/hello/ui/index.html` 加载 | 通过 |
| 会话令牌注入 | `tokenPresent=true` |
| 正确令牌 `plugin_rpc('ping')` | 通过，返回 `plugin_id=hello` |
| 错误令牌 | 被拒：`invalid session token` |
| `quit_app` | 被拒：只允许 coach/panel/pet/settings |
| `get_app_config` | 被拒：只允许 coach/panel/pet/settings |
| 外部导航 | 被拦，URL 仍为 `plugin.localhost/hello/hello/ui/index.html` |

证据：`desktop-companion/nh-tmp/p1-hello-report.json`，SHA-256 `cb98faf024989b767d4cbe99d783cbd58a96b039c7a925f27ef0d0121694094e`。

## 现有桌宠回归

- 无 `PET_PLUGIN_HELLO` 启动调试主程序，桌宠窗口正常，右键菜单出现「待办」「AI 协作复盘」「设置」。
- 设置浮层打开，点「模型设置…」打开独立窗口；窗口加载了已保存的接口地址 `http://127.0.0.1:8788/v1` 和模型名，密钥保持隐藏。说明 `open_settings_window`、`get_model_settings` 在 settings 窗口仍被允许。
- 从右键菜单打开「AI 协作复盘」，窗口加载真实数据：每日会话图、综合分 43 分、全部会话导航；说明 `coach_snapshot` / `coach_insights` 在 coach 窗口仍被允许。
- 调试进程已关闭；生产 exe 未替换。

## 未完成

- **sidecar 监督未接主程序**：P0 已用 stub 验证 Job Object/优雅退出/重启；主程序还没有 sidecar 注册表、健康检查、stdin token 和 NapCat 生命周期。这是 P2。
- **插件清单/安装器未做**：P1 只硬编码 hello；`plugin.json`、本地 zip 安装、版本目录、卸载和未验证标记是 P2/P3。
- **管理页代理未做**：`/management/*`、`js/*`、`/api/meta`、token 注入和 `pair.js` 跳过还没在 P4b 落地。
- **真实数据迁移未做**：P0-3 只用合成库；真实 notice-hub 副本、165 MB、旧服务停止和回滚仍需 dry-run。
- **未做第三轮设计复审**：P1 代码按已修订设计实现，但设计评审的第三轮复审仍未执行。

## 下一步

1. P2：sidecar 注册表 + 监督 + stdin token；先接一个本地 hello sidecar。
2. P3：插件清单和本地 zip 安装器，把 hello 从硬编码迁到清单。
3. P4a：待办 sidecar、看板和迁移向导；P4b：旧管理页代理。
