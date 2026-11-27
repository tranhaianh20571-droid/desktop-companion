import { useEffect, useState } from 'react'
import { CoachView } from '@/coach/CoachView'
import { SettingsView } from '@/coach/SettingsView'
import { PluginStoreView } from '@/pluginStore/PluginStoreView'
import { bridge } from '@/shell/ipc'
import { DEFAULT_CONFIG, withFallback, type AppConfig } from '@/shell/config'
import { PetView } from '@/pet/PetView'

export default function App() {
  const view = new URLSearchParams(window.location.search).get('window')
  if (view === 'coach') return <CoachView />
  if (view === 'settings') return <SettingsView />
  if (view === 'plugins') return <PluginStoreView />
  return <PetApp />
}

function PetApp() {
  const [config, setConfig] = useState<AppConfig>({ ...DEFAULT_CONFIG })
  const [ready, setReady] = useState(false)

  useEffect(() => {
    let cancelled = false
    bridge
      .getAppConfig()
      .then((raw) => {
        if (!cancelled) setConfig(withFallback(raw))
      })
      .catch(() => {
        if (!cancelled) setConfig({ ...DEFAULT_CONFIG })
      })
      .finally(() => {
        if (!cancelled) setReady(true)
      })
    return () => {
      cancelled = true
    }
  }, [])

  if (!ready) return <div className="boot">…</div>

  return (
    <PetView
      config={config}
      onConfigChange={(next) => setConfig(withFallback(next))}
    />
  )
}
