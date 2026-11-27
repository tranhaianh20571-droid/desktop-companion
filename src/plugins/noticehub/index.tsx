// NoticeHubPlugin 描述对象（草案 §9.3 #19）：第一个真实插件，读取群务台待办。
// 只做三件事：读取任务、映射卡片、提交动作；不重做采集/模型/推送。

import { useState } from 'react'
import type { PanelProps, PetPlugin } from '@/shell/pluginTypes'
import { TaskBoard } from './TaskBoard'
import { DEFAULT_SETTINGS, NoticeHubSettingsPanel, type NoticeHubSettings } from './settings'

function strSetting(api: PanelProps['api'], id: string, key: string, fallback: string): string {
  const v = api.getSetting(id, key)
  return typeof v === 'string' ? v : fallback
}
function numSetting(api: PanelProps['api'], id: string, key: string, fallback: number): number {
  const v = api.getSetting(id, key)
  return typeof v === 'number' ? v : fallback
}

let sessionSettings: NoticeHubSettings | null = null

function NoticeHubPanel({ api, pluginId }: PanelProps) {
  const [settings, setSettings] = useState<NoticeHubSettings>(() => sessionSettings ?? ({
    apiBase: strSetting(api, pluginId, 'apiBase', DEFAULT_SETTINGS.apiBase),
    token: strSetting(api, pluginId, 'token', DEFAULT_SETTINGS.token),
    refreshMs: numSetting(api, pluginId, 'refreshMs', DEFAULT_SETTINGS.refreshMs),
  }))
  const [showSettings, setShowSettings] = useState(false)

  return (
    <div className="noticehub-panel">
      <div className="noticehub-panel__toolbar">
        <button type="button" onClick={() => setShowSettings((v) => !v)}>
          {showSettings ? '返回待办' : '连接设置'}
        </button>
      </div>
      {showSettings ? (
        <NoticeHubSettingsPanel value={settings} onChange={(next) => { sessionSettings = next; setSettings(next); setShowSettings(false) }} />
      ) : (
        <TaskBoard
          apiBase={settings.apiBase}
          token={settings.token}
          refreshMs={settings.refreshMs}
        />
      )}
    </div>
  )
}

const noticehubPlugin: PetPlugin = {
  id: 'noticehub',
  name: '待办',
  icon: '📋',
  menuOrder: 10,
  Panel: NoticeHubPanel,
  settings: {
    apiBase: DEFAULT_SETTINGS.apiBase,
    token: DEFAULT_SETTINGS.token,
    refreshMs: DEFAULT_SETTINGS.refreshMs,
  },
  enabled: true,
}

export default noticehubPlugin
