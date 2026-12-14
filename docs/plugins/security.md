# 安全模型

## 信任边界

- 插件代码以**当前用户权限**运行；侧车同样是普通用户进程，没有沙箱、没有提权。
- 宿主只做能力代理：窗口、`plugin_rpc`、端点白名单、进程监管。它不理解插件业务。
- 官方收录 ≠ 安全审计：`official/` 的签名只证明“这个 zip 与发布者签名一致”，不证明代码无害。
- 本地安装的包始终标记“本地安装 · 未验证”，不会获得官方身份，也不会自动更新。

## 页面隔离与存储

- 每个插件窗口是独立 webview，页面资源由宿主从包内读取，路径经过 canonicalize 越界检查。
- 所有插件页面共享 origin `http://plugin.localhost`（路径前缀不同）。**localStorage / IndexedDB 因此是同源共享的**：不要把密钥、令牌或用户隐私写进浏览器存储；需要持久化时写入侧车的 `${dataDir}`，并由插件自己加密。
- 插件不能直接使用 Tauri 命令；只有 `plugin_rpc` 一个通道，令牌与窗口绑定。

## CSP

插件响应头固定为：

```text
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
img-src 'self' data: asset: http://asset.localhost;
connect-src 'self' ipc: http://ipc.localhost;
object-src 'none'; base-uri 'none'
```

- 内联 `<script>` 被拒绝；页面必须把脚本放进包内 `.js` 文件。
- 不允许直接访问外网；网络请求走侧车，由侧车自己决定上游。
- `connect-src` 必须保留 `ipc:` 与 `http://ipc.localhost`，否则 Windows 上 `invoke` 失败。

## 密钥归属

- 模型密钥属于插件：由插件保存（本机复盘插件用 DPAPI，熵 `desktop-companion/model-key/v1`），宿主从不读取。
- 密钥不得写入日志、`current.json`、插件包或治理文档。
- 卸载插件保留 `data/`，密钥随之保留；重装后可继续使用，除非用户主动清除。

## 完整性与常驻授权

- 安装时记录每个文件的相对路径、大小与 sha256 到 `current.json`。
- 常驻（`lifecycle: pet`）需要同时满足：插件 id 在 `src-tauri/official-ids.txt`，且启动前清单比对为 `ok`。仅把 `current.json` 的 `source` 改成 `official` 不会获得常驻自启。
- 贴边窗口的自启动（`autostart`）走的是同一道门：同样的 id 白名单，同样的清单比对。不满足的插件仍可安装、仍能由用户打开该窗口，只是窗口不会自己出现。
- 文件被改动后重启，`integrity` 变为 `modified`，常驻侧车不启动，商店显示“文件已修改，需重装”。
- 完整性校验不信任 mtime；每次启动按清单逐文件比对。

## 安装确认

- 商店在任何安装前展示包内声明的能力（是否含侧车、窗口数、设置行、菜单项、随桌宠自动打开的窗口数），并要求二次点击确认。
- 官方包同时展示实测 sha256 前 12 位与体积；签名未通过时安装按钮禁用。
- 失败发生在停止旧版本之前：签名、清单、解压任一失败都不会关闭已打开窗口或改动已安装文件。
