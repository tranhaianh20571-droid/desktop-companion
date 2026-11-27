# 安装后应看到什么

1. 插件商店的本地安装成功后，右键菜单出现“示例插件”，设置浮层出现“示例设置”。
2. 点“示例插件”打开主窗口；窗口顶部一行提示，下面是 8 个按钮。
3. `ping` 返回 `{"ok":true,...}`；`plugin.info` 返回插件 id、版本、窗口列表。
4. `sidecar.health` 返回 `{"ok":true}`。
5. `sidecar.call /echo` 返回 `{"echo":{...}}`，包含 `from` 与 `at`。
6. `sidecar.call /slow` 约 5 秒返回；期间点 `ping` 仍然立即返回（侧车是多线程的）。
7. `sidecar.restart` 返回 `{"ok":true}`；随后 `sidecar.health` 仍成功。
8. `window.open second` 打开设置窗口；关掉两个窗口后 `coach-sidecar` 对应的 Python 进程退出（任务管理器里不再有它）。
9. 卸载后菜单与设置行消失。

## 常见失败与含义

- `sidecar is not running`：首次调用会自动拉起一次；仍然失败时看 `logs/host-stdio.log` 与 `logs/sidecar.log`。
- `endpoint not allowed`：调用了清单 `endpoints[]` 里没有的 id。
- `token_invalid`：页面拿到的 `__PLUGIN_TOKEN__` 与宿主会话不一致。
- 页面白屏且控制台报 CSP：检查是否有内联 `<script>`；本示例全部使用外链。
