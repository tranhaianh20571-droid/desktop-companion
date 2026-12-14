# 插件契约文档

桌宠是插件宿主：它只提供窗口、`plugin_rpc`、侧车监管和签名目录，不包含任何具体业务功能。任何插件只要满足本目录的契约，就能通过「插件商店 → 从本地 zip 安装」接入；官方目录里的包额外经过签名验证。

## 阅读顺序

1. [清单 manifest](manifest.md) — `plugin.json` 的字段、校验规则与窗口声明。
2. [RPC](rpc.md) — 页面与宿主之间的 10 个方法、令牌和错误信封。
3. [侧车 sidecar](sidecar.md) — 本机子进程的启动、健康检查、端点白名单与退出。
4. [打包](packaging.md) — zip 布局、体积上限、签名与官方目录。
5. [安全](security.md) — 权限、CSP、密钥归属、未验证来源与完整性。

## 最小可用插件

仓库内 `examples/hello-plugin/` 是一个不含侧车的静态插件：一个窗口、一个菜单项、一张进度环。把它打成 zip 后从商店本地安装即可看到入口。

```text
hello-plugin/
├─ plugin.json
└─ ui/index.html
```

## 版本锚点

- `schemaVersion`：当前固定 `1`。宿主拒绝其他值。
- `engines.api`：RPC 契约版本，当前固定 `1`。
- `engines.pet`：宿主 semver 范围，例如 `">=0.1.0, <0.2.0"`。不匹配的插件仍会出现在已安装列表与商店，但菜单不显示，并给出原因。
- 宿主版本目前是 `CARGO_PKG_VERSION = 0.1.1`；改成产品号是后续单独版本动作。0.1.1 起支持贴边窗口（`role: "edge"`）、`autostart`、`window.setRegions`、`menu.hidden`、`menu.setVisible` 和 `pluginactivate`，用到它们的插件把 `engines.pet` 写成 `">=0.1.1, <0.2.0"`。

## 官方插件仓库

| 插件 | 仓库 | 说明 |
|---|---|---|
| 待办 `com.desktopcompanion.todo` | 本工作区历史插件包 | 采集群务台消息，`lifecycle=pet` |
| AI 协作复盘 `com.desktopcompanion.coach` | `desktop-companion-coach-plugin`（与宿主工作区并列） | 只读 ZCode 会话，`lifecycle=window` |
