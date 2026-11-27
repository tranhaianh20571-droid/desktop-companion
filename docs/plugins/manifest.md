# 清单 manifest

每个包根目录必须有 `plugin.json`。宿主在安装前解析并校验；不通过直接拒绝安装，已有版本与窗口不受影响。

## 顶层字段

| 字段 | 必填 | 说明 |
|---|---|---|
| `schemaVersion` | 是 | 必须为 `1`。 |
| `id` | 是 | 反向域名，小写字母/数字/`-`/`.`，≤64 字符，首字符为字母或数字。 |
| `name` | 是 | 展示名。 |
| `version` | 是 | 规范化 semver（`0.1.0`，不能写 `v0.1.0` 或 `0.1`）。 |
| `engines.pet` | 是 | 宿主版本 semver 范围，如 `">=0.1.0, <0.2.0"`。 |
| `engines.api` | 是 | RPC 契约版本，当前固定 `1`。 |
| `entry.ui` | 是 | 默认窗口页面，包内安全相对路径。 |
| `contributes.windows` | 是 | 至少一个窗口。 |
| `contributes.menu` | 否 | 右键菜单项；见下。 |
| `contributes.settings` | 否 | 设置浮层的行；见下。 |
| `permissions` | 否 | 对象，当前只有 `sidecar`/`notifications` 布尔值；**宿主解析但不据此限制能力**，商店只展示。 |
| `sidecar` | 否 | 本机子进程声明；见 `sidecar.md`。 |

## 窗口 `contributes.windows[]`

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | 小写字母/数字/`-`，≤32 字符；同一插件内唯一。 |
| `title` | 是 | 原生窗口标题。 |
| `width` / `height` | 是 | 逻辑像素，打开时的初始尺寸。 |
| `minWidth` / `minHeight` | 否 | 最小尺寸。 |
| `ui` | 否 | 该窗口自己的页面路径；缺省用 `entry.ui`。 |
| `role` | 否 | 只支持 `popup`：无边框、透明、置顶、贴桌宠、不进任务栏。 |

窗口 id `management` 有历史兼容语义：页面从 `/<pluginId>/management/index.html` 读取。新插件建议用普通 id + `ui` 指定页面。

## 菜单 `contributes.menu`

```json
{ "label": "AI 协作复盘", "icon": "ui/icon.svg", "order": 20, "window": "coach" }
```

- `label`：菜单文字；缺省用插件名。
- `icon`：包内 png/svg，≤64 KiB，以 data URL 传给宿主 UI。图标是图片，不随悬停换色。
- `order`：越小越靠前，缺省 100。
- `window`：点击后打开的窗口 id，必须已声明；缺省打开第一个窗口。

菜单只由已安装且 `engines.pet` 匹配的插件驱动，宿主没有硬编码的业务入口。

## 设置行 `contributes.settings[]`

```json
{ "label": "模型设置", "icon": "ui/icon-model.svg", "window": "model", "order": 20 }
```

`window` 必须指向本插件已声明的窗口，否则安装被拒。`label` 为空时用插件名。

## 布局基线

宿主窗口尺寸按“基线 + 超出行数”计算：菜单基线 3 行（一个插件 + 插件商店 + 设置），设置基线 1 条插件行；每多一行，原生 surface 加高 40px（菜单）或 54px（设置），上限 16 行。插件数量和设置行数决定 `extraRows`，详情见 `src-tauri/src/surface.rs` 与 `src/pet/popupLayout.ts`。
