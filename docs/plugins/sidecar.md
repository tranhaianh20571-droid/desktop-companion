# 侧车 sidecar

插件可以声明一个本机子进程，用来读本地数据库、跑采集或处理长任务。宿主负责启动、令牌、健康检查、并发限制、日志与退出。

## 清单

```json
"sidecar": {
  "command": "bin/my-sidecar.exe",
  "args": ["--port", "${port}", "--data-dir", "${dataDir}", "--log-file", "${logFile}"],
  "health": { "path": "/health" },
  "lifecycle": "window",
  "limits": { "maxInFlight": 4 },
  "endpoints": [
    { "id": "health", "method": "GET", "path": "/health", "timeoutMs": 5000, "maxBytes": 65536 },
    { "id": "snapshot", "method": "POST", "path": "/api/snapshot", "timeoutMs": 30000, "maxBytes": 8388608 }
  ]
}
```

- `command`：包内相对路径；启动前校验存在。
- 四个占位符：`${port}` 宿主选定端口、`${logFile}` 侧车日志、`${dataDir}` 插件数据目录、`${pluginId}` 插件 id。替换发生在启动参数里，未出现的占位符忽略。
- `health.path`：必须以 `/` 开头；宿主用 **GET** 请求并校验返回 JSON。探针不计入并发上限。
- `lifecycle`：`window`（缺省）随最后一个窗口关闭而停止；`pet` 随桌宠常驻。`pet` 还要求插件 id 在 `src-tauri/official-ids.txt` 且文件清单完整性为 `ok`。
- `limits.maxInFlight`：1–8，缺省 2；只统计 `sidecar.call`，超出返回 `busy`。
- `endpoints[]`：RPC 白名单。每项必须有唯一 `id`、`method`（`GET`/`POST`）、以 `/` 开头且不含 `..` 的 `path`、`timeoutMs`、`maxBytes`。

## 启动与令牌

1. 宿主用 `CREATE_NO_WINDOW` 启动进程（Windows 不弹终端）。
2. 向 stdin 写入一行令牌，随后关闭写入端或保留管道。
3. 侧车监听 `127.0.0.1:<port>`，每个请求必须带 `X-Token: <令牌>`，否则返回 401。
4. 宿主轮询 `/health`（带 `X-Token`），通过后才标记 `running`。
5. 进程放入 Job Object（`KILL_ON_JOB_CLOSE`），桌宠退出时不会留下孤儿。

侧车必须忽略 argv 之外的注入，不读取插件包外的可写路径。

## 调用与 `{id}`

- `sidecar.call` 把 `params` 作为 JSON body 发给端点；`GET` 端点不带 body。
- 只有 `path` 含 `{id}` 时才从 body 删除顶层 `id` 并替换路径；不含占位符的路径原样转发。
- 响应超过 `maxBytes` 返回 `invalid_response`；超时返回 `timeout`；连接拒绝返回 `refused`。
- 首屏可并发多个调用；把 `maxInFlight` 设成能覆盖首屏并发数（本机复盘插件为 4）。

## 长任务

请求超过约 30 秒时，建议端点只返回 `jobId`，另设 `job.status` / `job.result` / `job.cancel`：

- `job.status` 响应保持 <4 KiB，供 UI 轮询；
- 取消应在 1 秒内生效并断开上游连接；
- 任务结果放 `job.result`，不要塞进状态。

## 日志与退出

- 侧车自己的日志写 `${logFile}`（例如 `logs/sidecar.log`）。
- 宿主捕获 stdout/stderr 到同目录 `host-stdio.log`，超过 4 MiB 轮转为 `.1`。
- 关闭时宿主向 stdin 写 `shutdown`，等待 10 秒；超时后结束进程。侧车应尽快退出，不阻塞宿主的窗口关闭。
- 窗口关闭后 2 秒内不应残留侧车进程（`pet` 生命周期除外）。
