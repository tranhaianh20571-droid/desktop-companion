// 插件设置面板（草案 §9.3 #24）：API 地址、令牌（不回显）、刷新间隔。
// 令牌不写日志、不随配置持久化到明文文件（第一阶段仅内存保存）。

import { useState } from 'react'
import { DEFAULT_API_BASE, assertLoopback } from './api'

export interface NoticeHubSettings {
  apiBase: string
  token: string
  refreshMs: number
}

export const DEFAULT_SETTINGS: NoticeHubSettings = {
  apiBase: DEFAULT_API_BASE,
  token: '',
  refreshMs: 20000,
}

interface Props {
  value: NoticeHubSettings
  onChange: (next: NoticeHubSettings) => void
}

export function NoticeHubSettingsPanel({ value, onChange }: Props) {
  const [draftBase, setDraftBase] = useState(value.apiBase)
  const [draftToken, setDraftToken] = useState(value.token)
  const [draftRefresh, setDraftRefresh] = useState(String(value.refreshMs))
  const [error, setError] = useState('')

  const save = () => {
    try {
      assertLoopback(draftBase)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'API 地址无效')
      return
    }
    const ms = Number(draftRefresh)
    if (!Number.isFinite(ms) || ms < 2000) {
      setError('刷新间隔至少 2000 毫秒')
      return
    }
    setError('')
    onChange({ apiBase: draftBase.trim(), token: draftToken, refreshMs: ms })
  }

  return (
    <div className="nh-settings">
      <h2>群务台设置</h2>
      <label>
        API 地址
        <input value={draftBase} onChange={(e) => setDraftBase(e.target.value)} />
      </label>
      <p className="nh-settings__hint">只允许本机回环地址（127.0.0.1 / localhost）。</p>
      <label>
        访问令牌（可不填）
        <input
          type="password"
          value={draftToken}
          onChange={(e) => setDraftToken(e.target.value)}
          placeholder="留空会自动使用本机群务台的令牌"
          autoComplete="off"
        />
      </label>
      <p className="nh-settings__hint">桌宠会自动读取本机群务台安装目录里的令牌，一般不用填。填写后以填写的为准，只保存在本次运行内存。</p>
      <label>
        刷新间隔（毫秒）
        <input value={draftRefresh} onChange={(e) => setDraftRefresh(e.target.value)} inputMode="numeric" />
      </label>
      {error && <p className="nh-settings__error" role="alert">{error}</p>}
      <button type="button" onClick={save}>保存</button>
    </div>
  )
}
