# 打包与官方目录

## zip 布局

```text
plugin.json                 # 必须在根目录
ui/index.html               # entry.ui
ui/...                      # 静态资源
bin/my-sidecar.exe          # sidecar.command（可选）
NOTICE.md                   # 可选
```

- 不允许绝对路径、`..` 或 zip 条目逃逸。
- 条目数 ≤2000；解压后总量 ≤200 MiB；zip 本体 ≤200 MiB。
- 包只放代码与静态资源，**绝不放用户数据、日志或密钥**。
- 入口 UI 与 sidecar 可执行文件缺失会在安装前被拒绝。

## 图标

- 菜单与设置行图标：包内 png/svg，≤64 KiB；宿主转成 data URL 下发。
- 图标是图片，不参与悬停变色；SVG 不要依赖外部字体或外链。

## 前端限制

- 插件页面由宿主以 `plugin://` 协议提供，并附带 CSP：
  `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: asset: http://asset.localhost; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'`。
- **不允许内联 `<script>`**（会被 CSP 拒绝，页面表现为不执行而不是白屏）。
- `connect-src` 只允许 `ipc:` 与 `http://ipc.localhost`；插件不要直接 fetch 外网，统一走 `plugin_rpc` → 侧车。

## 版本一致性

- `plugin.json` 的 `version` 必须是规范化 semver。
- 侧车 crate 的 `Cargo.toml` 版本必须与 `plugin.json` 一致；`python build.py` 会拒绝不一致。
- 打包脚本从 `plugin.json` 取版本，输出 `dist/<name>-<version>.zip`。

## 官方目录

`desktop-companion/official/` 是可投放目录，宿主启动时扫描，不依赖索引文件：

```text
official/
├─ todo-0.9.58.zip
├─ todo-0.9.58.sig
├─ coach-0.1.1.zip
└─ coach-0.1.1.sig
```

- `.sig` 与 zip 同名（去掉 `.zip` 加 `.sig`），内容是小写 hex 的 64 字节 ed25519 签名，无版本头。
- 签名对象是 zip 的**原始字节**。
- 验签通过才标记“官方”并可一键安装；缺 `.sig` 或签名不匹配显示“未验证”，只能本地安装。
- 换包不重编宿主：把新 zip 与 `.sig` 放进 `official/`，重开商店即可。
- 同一个插件可以在目录里留多份签名版本；商店每个插件 id 只占一个位置，只列最新一版。比已安装版本旧的包不出现在商店里，更新后不会留下旧版本的残余卡片。
- 安装包必须同时携带 `official/`（`bundle.resources` 映射到 `official/`）；debug 构建优先读源码目录 `official/`，方便改包后立即验证。

### 签名流程

```bash
# 生成密钥（仓库外；SIGNING_KEY 指向私钥 JSON）
node scripts/generate-signing-key.mjs

# 为 official/ 里每个 zip 写同名 .sig
SIGNING_KEY=/path/to/signing-key.json node scripts/sign-packages.mjs

# 校验：缺 sig、缺 zip、签名不匹配都失败
SIGNING_KEY=/path/to/signing-key.json node scripts/sign-packages.mjs --check
```

- 开发用独立密钥；`plugin_signature.rs` 只在 `debug_assertions` 下编译开发公钥。
- release 构建必须通过 `PET_SIGNING_PUBLIC_KEY` 提供生产公钥；未提供时所有官方包验签失败，不会退回开发密钥。
- 私钥不进仓库、不进 zip、不进发布物；丢失需发版换公钥。

## 发布检查清单

- [ ] `npm test`（含边界门禁）、`npm run build`
- [ ] `src-tauri\scripts\windows-cargo.cmd check`、`test --lib`、`build`
- [ ] `sign-packages.mjs --check` 通过
- [ ] 安装包解包后存在 `official/<name>.zip` 与 `.sig`
- [ ] 干净机器只带 `desktop-companion.exe + official/` 启动，商店能装、菜单能开、卸载保留数据
