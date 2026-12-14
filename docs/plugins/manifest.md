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
| `title` | 普通窗口与 `popup` 必填 | 原生窗口标题。`edge` 窗口可省略，缺省用插件名。 |
| `width` | 是 | 逻辑像素。普通窗口与 `popup`：打开时的初始宽度；`edge`：贴边窗口的宽度，必须大于 0。 |
| `height` | 普通窗口与 `popup` 必填 | 逻辑像素，打开时的初始高度。`edge` 窗口可省略，写了也不生效：高度由宿主取主显示器工作区的高度。 |
| `minWidth` / `minHeight` | 否 | 最小尺寸，只对普通窗口生效。 |
| `ui` | 否 | 该窗口自己的页面路径；缺省用 `entry.ui`。 |
| `role` | 否 | 缺省是普通窗口。`popup`：无边框、透明、置顶、贴桌宠、不进任务栏。`edge`：贴在主显示器右上角的贴边窗口，见下。其它值拒绝安装。 |
| `autostart` | 否 | 布尔，缺省 `false`。只允许写在 `role: "edge"` 的窗口上；写在其它窗口上（即使写 `false`）拒绝安装。含义见「自启动」。 |

窗口 id `management` 有历史兼容语义：页面从 `/<pluginId>/management/index.html` 读取。新插件建议用普通 id + `ui` 指定页面。

## 贴边窗口 `role: "edge"`

```json
{ "id": "rail", "role": "edge", "autostart": true, "width": 480 }
```

给常驻在屏幕边缘的小挂件用：宿主只负责窗口和定位，页面内容与哪些地方可交互全部由插件决定。

- **样式**：无边框、透明、置顶、不进任务栏、不可缩放（也不能最大化或最小化）、无阴影。缩放快捷键不生效，页面缩放固定为 100%。
- **位置与尺寸**：主显示器工作区的右上角。`x = 工作区右边 − width`，`y = 工作区顶边`，高 = 工作区高度。`width` 按主显示器的缩放换算成物理像素；超过工作区宽度时取工作区宽度。显示器、缩放或工作区变化（改分辨率、任务栏自动隐藏等）时宿主自动重新贴边。窗口不随桌宠拖动。
- **页面坐标**：窗口按逻辑像素定位和定尺寸，所以页面里 `window.innerWidth` 等于清单 `width`，`window.innerHeight` 等于工作区的逻辑高度。
- **不抢焦点**：创建、显示、被再次打开（菜单项、设置行、`window.open`）时都不激活窗口，键盘焦点留在用户正在用的窗口；用户点击窗口里的内容时它才获得键盘焦点。
- **默认整窗点击穿透**：窗口一出现，鼠标事件全部落到下层窗口，窗口从隐藏恢复显示时也回到整窗穿透。页面调用 [`window.setRegions`](rpc.md) 上报交互区域之后，只有这些矩形内的点击交给页面，其余位置仍然穿透；不上报就一直整窗穿透。

### 自启动 `autostart`

- `autostart: true` 的 `edge` 窗口在两种时机自动打开：宿主启动并加载完已安装插件之后；插件被安装、更新或回滚之后。插件被卸载或替换时窗口随之关闭。
- 只有**官方插件**且文件清单完整性为 `ok` 才真正自启动，判定与常驻侧车（`lifecycle: pet`）相同，见[安全](security.md)。其它插件照样能安装，也能从菜单打开这个窗口，只是不会自己打开；宿主会在 `plugin-window.log` 里记一条 `edge window autostart skipped`。
- 商店在卡片和包详情里把它列为能力「N 个随桌宠自动打开的窗口」，用户确认安装前就能看到。
- 自启动不改变侧车的生命周期：侧车是否常驻仍只由 `lifecycle` 决定。

## 菜单 `contributes.menu`

```json
{ "label": "AI 协作复盘", "icon": "ui/icon.svg", "order": 20, "window": "coach" }
```

- `label`：菜单文字；缺省用插件名。
- `icon`：包内 png/svg，≤64 KiB，以 data URL 传给宿主 UI。图标是图片，不随悬停换色。
- `order`：越小越靠前，缺省 100。
- `window`：点击后打开的窗口 id，必须已声明；缺省打开第一个窗口。
- `hidden`：布尔，缺省 `false`。为 `true` 时菜单项初始不渲染；插件启动后可调用 [`menu.setVisible`](rpc.md#运行时菜单显隐menusetvisible) 按需显示。这个运行时状态只保存在内存里，宿主重启后回到清单默认值。

菜单只由已安装且 `engines.pet` 匹配的插件驱动，宿主没有硬编码的业务入口。点击菜单项打开一个已经存在的窗口时，该窗口会收到 [`pluginactivate`](rpc.md#窗口激活事件pluginactivate) 事件，`detail.source` 为 `"menu"`。

## 设置行 `contributes.settings[]`

```json
{ "label": "模型设置", "icon": "ui/icon-model.svg", "window": "model", "order": 20 }
```

`window` 必须指向本插件已声明的窗口，否则安装被拒。`label` 为空时用插件名。

## 布局基线

宿主窗口尺寸按“基线 + 超出行数”计算：菜单基线 3 行（一个插件 + 插件商店 + 设置），设置基线 1 条插件行；每多一行，原生 surface 加高 40px（菜单）或 54px（设置），上限 16 行。插件数量和设置行数决定 `extraRows`，详情见 `src-tauri/src/surface.rs` 与 `src/pet/popupLayout.ts`。
