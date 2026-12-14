# 桌面伙伴

常驻桌面的深海军蓝小灯笼鱼，也是一个轻量插件宿主：窗口、`plugin_rpc`、侧车监管和签名商店都在宿主内，待办与 AI 协作复盘都是可安装、可卸载的插件。形象采用透明背景素材，带轻缓的上下浮动，托盘图标使用同一角色。

> 2026-11-27：复盘已从宿主整体迁出为独立插件 `com.desktopcompanion.coach`，宿主不再包含复盘、模型设置、模板或 LLM 代码（16 个命令已删除，边界门禁 0 命中）。插件商店改为扫描 `official/` 目录里的 `zip + .sig`，逐包验签后安装；安装记录文件清单并原子切换，常驻插件需 id 白名单 + 完整性 `ok`。待办插件仍为 0.9.58，复盘插件 0.1.1。下方部分旧描述保留作历史。

## 使用

1. 双击桌面快捷方式「桌面伙伴」（当前指向 `src-tauri/target/debug/desktop-companion.exe`）启动；生产 exe `成果/桌宠/desktop-companion-coach-ai.exe` 仍是旧版，未替换。
2. **右键小灯笼鱼**打开菜单，**再右键**收起。菜单只显示已安装插件贡献的入口（待办、AI 协作复盘）以及「插件商店」「设置」。
3. **按住小灯笼鱼拖动**；菜单、待办、设置开着时也能拖，内容跟着一起走。
4. 「待办」默认显示待处理，可切换待确认、已完成；卡片可确认、完成、恢复。会自动读取本机群务台安装目录里的访问令牌，一般不用填；「连接设置」里手动填的令牌优先，只保存在本次运行内存。
5. 「设置」里有锁定位置、点击说话开关和退出桌宠；插件贡献的设置行（如「待办管理」）也在这一层。待办和设置也可以点右上角关闭或按 Esc 收起。
6. 「插件商店」列出 `official/` 里验签通过的包；本地 zip 安装的插件标记“未验证”，不能常驻自启。

待办插件只借用看板卡片和状态分类，不使用完整三列看板及跨列拖拽。群务台仍是待办插件唯一的数据来源，操作失败不会把卡片误标成完成。

## AI 协作复盘（插件）

从插件商店安装复盘插件后，右键灯笼鱼选择「AI 协作复盘」打开独立窗口。左侧按项目和对话浏览，右侧分页查看提示词、习惯诊断、上下文与成本、节奏、产出、技能发现、学习和模板库；选中一条对话还能看逐轮诊断。内部工作区统一归组，其他同名项目合组，不改变文件位置。

AI 点评、规则解释、技能整理和练习题使用插件自己的「模型设置」窗口（任何兼容 OpenAI 接口的服务）。密钥由插件加密保存在本机，默认每次发送前先预览要发送的内容。

插件源码与打包在独立仓库 `desktop-companion-coach-plugin`（与宿主工作区并列）；契约见 [docs/plugins/](docs/plugins/README.md)。规则改编自 Microsoft AI Engineering Coach，见 [第三方声明](THIRD_PARTY_NOTICES.md)。

## 当前实现

- P0：透明置顶桌宠、拖动、固定台词、托盘、窗口位置持久化。
- P1：插件协议、清单校验、独立插件窗口、侧车监管、示例插件；新增插件不再修改宿主代码，走清单与商店。
- P2：插件商店、原子安装、文件清单完整性、ed25519 官方包验签。
- 原生层在 pet/menu/panel 三种尺寸间切换，按物理坐标保留紧凑宠物位置，并处理屏幕边缘与 DPI。
- 本机 HTTP 经 `noticehub_request` 受控命令发起，只允许 HTTP 回环 origin、5 秒超时、禁止重定向，令牌不写日志或文件。

设计依据：[当前交互修订](docs/designs/desktop-companion.md)、[插件契约](docs/plugins/README.md)。旧设计的双窗口、URL 分发和三列拖拽已经被该修订替代。

## 开发与构建

需要 Node、Rust、MSVC Build Tools、Windows SDK 和 WebView2。

```bash
npm install
npm run build
npm test
```

Windows 原生构建入口（项目根目录运行，脚本使用本机完整的 SDK 22621）：

```cmd
src-tauri\scripts\windows-cargo.cmd check
src-tauri\scripts\windows-cargo.cmd test --lib
src-tauri\scripts\windows-cargo.cmd build
```

Git Bash 调用 Windows 命令时使用 `MSYS_NO_PATHCONV=1 cmd.exe /c`，避免 `/c` 被路径转换。开发浏览器预览仅用于调试，原生窗口尺寸和本机通信以桌宠 exe 的实际表现为准。

## 验证范围与边界

- 前端包含真实组件交互测试：右键→待办不创建新窗口、分组切换、失败保留卡片、确认后重新读取、空状态；以及配置与请求校验。
- Rust 包含窗口锚点往返、DPI/边界、回环 URL/动作限制、临时 HTTP 服务 GET/POST 与认证头测试。
- 真实群务台待办的端到端验证需要有效令牌，测试不往真实库写合成任务。
- 令牌自动读取：原生层在 `%LOCALAPPDATA%\Programs
otice-hub*\.env` 找 `NOTICEHUB_WEB_TOKEN`（可用环境变量 `DESKTOP_COMPANION_NOTICEHUB_DIR` 指定目录），令牌只在原生层使用，不传给网页、不写日志。
- 未交付：安装包/自启动、长期运行验收和更丰富的陪伴素材。

配置和窗口位置保存在应用数据目录；业务数据、模型调用与密钥归各插件及其侧车管理，宿主不读。构建前先退出桌宠，`target/debug/desktop-companion.exe` 会被运行中的进程锁定。官方包签名校验用 `node scripts/sign-packages.mjs --check`。
