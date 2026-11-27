# 桌宠插件化评审上下文

> 供独立 Goldfish 评审使用的只读上下文。不要修改本文件或项目代码。所有结论需给出代码路径或事实依据；未验证的行为标记为 spike。

## 锚定方案

桌宠变成纯插件宿主，不内置待办与复盘；右键菜单和设置页只显示已安装插件。官方收录制商店上架「待办」和「AI 协作复盘」，两者都不预装，另提供带警告的 GitHub Release 手动安装入口。两个插件完全独立、各自配置模型；插件包由清单、预构建前端和可选后台组件组成，后台组件随桌宠启动和退出。待办插件取代群务台的网页与托盘，首次安装时把本机现有数据复制迁移到插件数据目录，安装包本身不含任何用户数据；AI 复盘保留独立窗口，由插件提供。

## 已确认的用户决策

1. 放弃「钉钉/微信/QQ 客户端关闭时仍持续生成待办」；客户端保持打开，持续监听仍依赖它们。
2. 群务台不再提供网页；待办以插件安装，内容和配置进入插件面板与设置。
3. AI 协作复盘是独立插件，不与待办打包。
4. 每个插件各自配置模型，不做共享模型服务。
5. 插件包允许携带后台可执行组件（sidecar）。
6. 商店为官方收录制，同时提供手动 GitHub Release 安装；两个官方插件只上架、不预装。
7. sidecar 跟随桌宠生命周期：桌宠启动时拉起，退出时停止。
8. 首次安装待办插件时，把现有群务台数据复制迁移到插件数据目录；插件包不含用户数据；旧安装保留用于回滚。

## 现有代码事实（需评审员自行核对）

- `desktop-companion` 是 Tauri 2 + React/TypeScript + Vite + Vitest，Windows WebView2。
- 插件目前是编译期静态注册：`src/plugins/index.ts` 导入 `noticehubPlugin` 和 `examplePlugin`；`src/shell/pluginTypes.ts` 的 `PetPlugin` 只有 id/name/icon/menuOrder/Panel/settings/enabled/quips，没有版本、清单、权限、外部加载、安装/卸载。
- `src/panel/PanelHost.tsx` 把插件 Panel 直接渲染在桌宠 webview；`src/shell/shellApi.ts` 的 `getSetting(pluginId,key)` 接受任意 pluginId，没有调用者绑定；没有 `setSetting`。
- `src/pet/PetView.tsx` 在模块加载时计算 enabled 插件，硬编码待办与 AI 复盘入口；`src/pet/PetSettings.tsx` 硬编码「模型设置…」。
- `src-tauri/src/lib.rs` 注册了 noticehub_request、read_task_media、coach_snapshot、coach_insights、ai_prepare/send/discard、get_model_settings、templates_*、open_coach_window、open_settings_window 等插件专属命令；`tauri.conf.json` 的 CSP 允许 ipc: 和 http://ipc.localhost。
- `src-tauri/src/coach.rs` 只读 ZCode SQLite；`src-tauri/src/llm.rs` 用 DPAPI 保存模型密钥；`src-tauri/src/noticehub.rs` 从旧安装 `.env` 自动读 token，并在空 token 时回退。
- AI 复盘目前是一个独立 Tauri 窗口（CoachView），不是插件；代码量约：coach.rs 1000 行、coach_ai.rs 600 行、llm.rs 900 行、CoachView.tsx 500 行、tabs.tsx 900 行。
- 旧群务台：Python 服务，安装目录 `C:\Users\34292\AppData\Local\Programs\notice-hub-v1.1.0`；8765 OneBot、8766 web/API；`.env` 含 web token、模型 key、群白名单、平台开关；主库 `data/digest.sqlite3`；媒体索引 `data/source-media/index.sqlite3`；媒体 blob 与 `data/files`；旧 launcher 有托盘、自启动、看门狗、更新和防火墙逻辑。待办插件目前只调用 `/api/tasks`、`/api/tasks/<id>` 和媒体接口。
- 旧 web 管理面远大于看板：设置、QQ/NapCat 扫码与状态、钉钉/微信开关、群白名单、日历、手机配对、备份、更新、防火墙、日志等。
- 数据目录不一定在安装目录：旧 launcher 会按 `.env` 的 `QQ_DIGEST_DATA_DIR`/日志目录解析。
- 当前没有插件签名、目录、哈希校验、版本兼容、回滚或撤销机制。

## 研究事实

- DeepSeek Harness：插件是包，`package.json` 声明 `dsh.bundle.patch` 与 `engines.dsh`；安装支持 npm、`github:owner/repo#ref`、git URL、本地路径、tarball；GitHub 源码安装不跑构建脚本，官方建议发预构建 npm/tarball，或固定 commit 并授予构建权限；Settings → Plugins 管理安装/更新/卸载；市场服务端重新解析包名、同一时间只做一个操作、明确“收录不等于安全背书”。
- VS Code/Obsidian/Raycast：manifest + 激活事件 + 宿主 API；Obsidian 桌面插件拥有完整本机权限；Raycast 扩展用 React/TS；市场审核强度差异大。生态扩张与信任成本直接冲突。
- Windows sidecar 以当前用户权限运行，宿主无法真正沙箱；哈希和收录只能证明来源/完整性，不能证明安全。
- WebView2 沙箱 iframe、自定义协议、CSP、焦点与 Tauri IPC 暴露需要 spike 验证，不能只靠推断。

## 评审要求

- 只读；不要修改任何文件。
- 先给最强反对意见和失败模式，再给可行的替代方案；不要复述方案。
- 每条关键结论给出证据（文件:行或事实来源）；无法验证的写明“需 spike”。
- 覆盖：插件边界与权限、UI 隔离、sidecar 信任与生命周期、数据迁移与回滚、版本兼容、商店治理、手动安装、两个独立模型配置、宿主/插件职责减法、v1 范围与分阶段。
- 不要提出“客户端关闭仍采集”，该需求已取消；不要提出云服务器；不要假设插件能直接调用任意 Tauri 命令；不要把商店收录当成安全保证。
