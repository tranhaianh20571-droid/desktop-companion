# 示例插件

最小可安装插件，用来验证宿主契约，不提供业务功能。

## 里面有什么

- `plugin.json`：两个窗口、菜单项（`window: "main"`）、设置行、一个 Python 侧车与三条端点。
- `ui/`：主窗口与设置窗口的静态页面；`ui/main.js` 通过 `plugin_rpc` 调用 8 个宿主方法。
- `bin/sidecar.py`：标准库侧车，读 stdin 令牌，校验 `X-Token`，`/health` 返回 JSON。
- `build.py`：打包成 `dist/hello-0.1.0.zip`。

## 安装

```bash
python build.py
```

在桌宠的插件商店里选择本地 zip 安装。安装后菜单出现“示例插件”，设置浮层出现“示例设置”。

## 契约要点

- 端点带参数一律用 POST，路径不带参数；`{id}` 只用于路径替换。
- 非 2xx 返回 `{"error": "<code>"}`；宿主会把它变成 `{code, message, retryable}`。
- 侧车 `stdout`/`stderr` 由宿主写进 `logs/host-stdio.log`，侧车自己的日志写到 `--log-file`。
- 页面禁止内联脚本；CSP 只允许 `self` 与 `ipc:`。
- `lifecycle: window`：两个窗口都关掉后侧车停止。
