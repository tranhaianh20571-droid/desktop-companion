# P4c：插件菜单与官方插件商店

> 日期：2026-11-21
> 阶段：P4c（menu + store）
> 结论：通过。桌宠右键菜单按已安装清单生成插件入口；新增独立插件窗口，提供已安装/官方商店、官方待办一键安装、本地 zip 安装、打开与卸载。官方安装使用内嵌 0.4.0 包，卸载保留插件数据；实测官方安装后旧数据目录仍在，看板可继续读取真实 4 条待办。

## 1. 范围

本阶段交付 v1 的插件菜单与本地商店壳：

- 右键菜单只显示已安装清单插件；未安装时没有「待办」入口。
- 「插件商店」入口同时出现在右键菜单和桌宠设置浮层。
- 插件窗口包含：
  - **已安装**：版本、来源、是否含 sidecar、窗口数、打开、卸载（二次确认）。
  - **插件商店**：官方收录待办、版本、权限披露、安装/打开。
  - **本地 zip**：输入路径安装，红色未验证提示。
- 官方目录 v1 只列待办；复盘插件 v1.1 不进商店。
- 卸载只移除程序版本，保留 `data/` 与 `logs/`；重装后数据仍在。
- 安装/卸载前停止该插件 sidecar 并关闭其窗口，避免旧进程占用版本目录。

本阶段不做：GitHub 链接安装、远程商店合并、更新/降级/回滚 UI、删除插件数据选项、复盘插件上架。

## 2. 实现

### 2.1 宿主

- `plugin_registry.rs`
  - `PluginView` 新增 `menuLabel`、`menuOrder`、`defaultWindow`。
  - `manifest_from_zip()` 供安装前读取插件 id。
  - `uninstall_at()` 删除 `versions/` 与 `current.json`，保留 `data/`、`logs/`；清理 `.staging-*`。
- `plugin_store.rs`
  - 内嵌 `resources/todo-real-0.4.0.zip`；官方目录只有 `com.desktopcompanion.todo` v0.4.0。
  - `plugin_store_catalog()` 返回名称、版本、摘要、权限、窗口。
  - `plugin_store_install()` 把内嵌 zip 写到临时位置，以 `source=official` 安装，失败清理。
  - 单元测试：官方包安装、未知插件拒绝。
- `plugin_host.rs`
  - `prepare_replacement()`：停 sidecar、关闭该插件窗口、清理会话。
  - `plugin_install_local`：先读 zip 清单 id，再替换安装。
  - `plugin_uninstall`：先停 sidecar/关窗，再卸载。
  - `window.open` 排队建窗沿用 P4b 修复。
- `commands.rs`：新增 `open_plugins_window` / `open_plugins_store`，`PET_PLUGIN_STORE=1` 测试钩子。
- `build.rs` + `capabilities/default.json`：新增 `open_plugins_window`、`plugin_store_catalog`、`plugin_store_install`，`plugins` 窗口纳入宿主 capability。

### 2.2 前端

- `src/shell/pluginApi.ts`：插件列表、打开、本地安装、卸载、官方目录、官方安装、打开商店的类型化 IPC。
- `src/pluginStore/PluginStoreView.tsx` + `pluginStore.css`：
  - 蓝色主场、波浪背景、已安装/商店标签、卡片、官方/未验证徽章。
  - 官方安装、打开、卸载二次确认、本地 zip 路径安装。
  - 卸载说明“数据保留”；本地安装红色风险提示。
- `src/App.tsx`：`?window=plugins` 路由。
- `src/pet/PetView.tsx`：
  - 启动和每次开菜单刷新 `pluginApi.list()`。
  - 按 `menuOrder` 生成已安装插件菜单项；未安装时旧内置待办不显示。
  - 新增「插件商店」入口。
  - 菜单高度按条目数计算（head 55px + 40px/项，最高 240px）。
- `src/pet/PetSettings.tsx`：设置浮层新增「插件商店…」入口。
- `src/pet/PetIcons.tsx`：新增插件/商店图标。
- `src/pet/popupLayout.ts` / `surface.rs`：菜单高度上限 240，设置浮层加高到 346。

## 3. 验证

### 3.1 菜单

`pet-menu.png`：右键小鲸鱼显示 4 项：

`待办`（已安装清单插件）→ `AI 协作复盘` → `插件商店` → `设置`

- 待办项来自 `plugin_list`，不是旧静态注册；未安装时没有该项。
- 插件商店项打开独立窗口；设置项仍打开设置浮层。
- 前端测试覆盖：已安装插件点击调用 `plugin_open_window(id, defaultWindow)`；插件商店点击调用 `open_plugins_window`；未安装时菜单无待办。

### 3.2 商店与安装

| 场景 | 结果 |
|---|---|
| 已安装 tab（本地安装） | 显示 v0.4.0、含本机程序、2 个窗口、红色「本地安装 · 未验证」、打开/卸载 |
| 商店 tab | 官方待办 v0.4.0、摘要、权限披露、官方收录提示 |
| 商店 tab（未安装） | 显示「安装」按钮；前端测试调用 `plugin_store_install` |
| 官方安装（实机） | `current.json` 写入 `version 0.4.0`、`source official`、sha256 `ab075f…` |
| 安装前数据 | `data/migration/` 仍存在；官方安装后 sidecar 启动并重建 4 条真实待办快照 |
| 本地 zip | 路径输入 + 安装；来源显示未验证；不自动更新 |

### 3.3 卸载

通过商店 UI 两次点击「卸载」：

- `current.json` 与 `versions/` 被删除，`plugin_list` 变为空，商店显示「0 个已安装」。
- `data/`（含 `migration/`）和 `logs/` 保留。
- 卸载前 sidecar/窗口被停止/关闭；没有孤儿进程。
- 重装官方包后 `data/migration/` 仍存在，说明数据保留生效。

### 3.4 构建与测试

| 检查 | 结果 |
|---|---|
| Rust 全量测试 | 49 passed / 0 failed / 4 ignored |
| 前端测试 | 128 passed / 128（18 个文件） |
| 前端构建 | `tsc --noEmit && vite build` 通过 |
| 官方目录单测 | 内嵌 zip 安装为 v0.4.0/source official；未知插件拒绝 |
| 菜单/商店前端测试 | 菜单项、打开插件、打开商店、官方安装调用、本地 zip 调用、卸载二次确认 |

### 3.5 包与数据卫生

- 官方内嵌 zip SHA-256 与商店安装后的 `current.json.sha256` 一致：`ab075fa8…`。
- 插件包仍不含用户数据；安装/卸载只动插件目录，不碰旧群务台安装。
- 本地安装来源标记 `local`，界面红色未验证；官方来源标记 `official`，界面蓝色官方收录。

### 3.6 制品哈希

| 制品 | SHA-256 |
|---|---|
| `src-tauri/resources/todo-real-0.4.0.zip` | `ab075fa83383236ca55143bcbf5d2161db76b6fbf796b1f1c0f484edde8eaa32` |
| `plugin_store.rs` | `b28ecd7aa3172822dd055e8739ea38b7d565fadc3a76cc32776ed87fd1978284` |
| `plugin_registry.rs` | `950a8934d64e6e873f97fcfff50454c647be62b747d4513fc4787314512c84db` |
| `plugin_host.rs` | `c26cd702926dfaaa56efdcfe515513a12e158fca65bb3c27fa92a48fb4298b19` |
| `commands.rs` | `e342290bb764e294101d6a25954e0104c5abd30ea0ffeceb634c70363c59acc9` |
| `build.rs` | `ff3ec21a8b9de65c4e7bb8373d57fb7cde664fa78e813554551cdd9cf8ad8dc5` |
| `capabilities/default.json` | `cbccf1fd2ada2a875c4a3172568fdc66a29ec965648f7b28417df71fde9b98a7` |
| `PetView.tsx` | `7359a2f119be79751edacd2fc5c919d4a28053ea4eddfbb449900cfba010cd8b` |
| `PetSettings.tsx` | `69369bc3164777379e0051e931dc7eaa386c3d17491265024c7ca1719dee4a29` |
| `PetIcons.tsx` | `5a447d4e2d0d8775b4bd3a14230db57c644f094a98d1e4ed151f17c357f2771b` |
| `popupLayout.ts` | `2574ea9e9c81e079539fd3f1aebbc5a911e5875f99a398b495fd3620697152b9` |
| `styles.css` | `d37617964048dcc399e1a0cd84e3ada0a07f8f4bb1f395f6d092ce65c2935244` |
| `PluginStoreView.tsx` | `e32b14378a292aee9ee9406a7038c8cf15d734a9857da303a21f4d49f93731c5` |
| `pluginStore.css` | `db72a0958d21f77a4459ac8f5152a8d90dd2b0ae407dfbfd5368c320f4acdfc5` |
| `pluginApi.ts` | `1cdf983b2b5abfd54fa8bea865ccaa3b1d2ecba661dd5001fa89824471f509ec` |
| `App.tsx` | `f6b323bc1e5bb98a40de81c183cb3c932f6798690f125ff4a67b9bc08101331c` |
| `pet-menu.png` | `1aee78fe541acb37c7f299024ff22aa59d56a42f8d1422b62a75d2f45c6a80bb` |
| `store-installed2.png` | `8b60a3b5c5c0e06f5b14e50f36833bcebb14fa87b92f827c5d0681176547abfb` |
| `store-catalog3.png` | `5d22dfd8972815ef3b6fe6008c60bc3904d9222cdf762dfb8d4280a135c4d07b` |
| `store-after-uninstall.png` | `fd8e67b82b858a5e073d38bdac21205ed2f3f497ad100b81f084b1470f251602` |
| `store-before-install.png` | `9341412706e7f287bfaa900a2a9a28df945687a8914018dcf3323b1f12694070` |
| `store-installed-official.png` | `04536cdbfaa9e0e9748562b64572b24839d8290bcdb820aa4519b7f2651ac6c7` |
| `p4c-test2.log` | `143174b412a265cd79ec501857ed59835b0b58b88ea8ec68cc3f17fa4c0e20bf` |
| `p4c-frontend-test.log` | `0d19b913cfba0894c91fac446d379f0ba8c1af2f0dce3107e39da91627ecb5b3` |
| `p4c-frontend-build.log` | `e57df0fe37e1b096f6b5f792b1544002d4f6eaca05265d9eaa3939c6cc563672` |

## 4. 未做与限制

- 本地 zip 目前用路径输入，没有原生文件选择器；GitHub 链接安装、远程商店合并按 v1 边界未做。
- 没有更新/降级/回滚 UI；安装同 id 新版本会替换当前版本，旧版本不保留给用户选择。
- 卸载默认保留数据，没有“同时删除数据”选项。
- 官方目录内嵌在程序里，只有待办；复盘插件 v1.1 尚未上架。
- 旧内置 `noticehub` 面板代码仍在仓库中作为回退，但菜单不再显示；AI 协作复盘仍是内置入口，尚未做成可安装插件。
- 插件窗口与桌宠菜单是两套 UI；插件自己的设置页仍由插件 sidecar/README 提供。
- 生产 exe 未替换。

## 5. 下一步

1. 管理页写能力：开放平台开关、群白名单、扫码、Cookie、备份恢复、推送/模型配置，宿主代理与 sidecar 同步加端点。
2. 更新/回滚 UI 与 `current.json` 版本保留策略。
3. 真实迁移 gate：确认后停旧服务、恢复自启动/看门狗、切换生产数据目录。
4. sidecar 自动退避重启、DPAPI 按插件密钥、NapCat 生命周期、8765/8766 冲突。
