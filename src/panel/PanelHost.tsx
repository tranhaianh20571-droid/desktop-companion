// 插件面板直接嵌在桌宠窗口中；壳层提供打开/收起回调，插件不创建窗口。
import { Component, useEffect, useRef, useState, type ErrorInfo, type ReactNode } from 'react'
import { plugins } from '@/plugins'
import { buildRegistry } from '@/shell/pluginRegistry'
import { createShellApi } from '@/shell/shellApi'

interface Props {
  pluginId: string
  onClose: () => Promise<void>
  onOpen: (id: string) => Promise<void>
}

class PanelErrorBoundary extends Component<{ children: ReactNode }, { error: string }> {
  state = { error: '' }
  static getDerivedStateFromError(error: Error) { return { error: error.message } }
  componentDidCatch(_error: Error, _info: ErrorInfo) { /* 错误在面板内显示，不记录业务数据。 */ }
  render() {
    if (this.state.error) return <p role="alert" className="panel-error">此功能暂时无法显示，请收起后重试。</p>
    return this.props.children
  }
}

export function PanelHost({ pluginId, onClose, onOpen }: Props) {
  const [toast, setToast] = useState('')
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const closeButton = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    closeButton.current?.focus()
    return () => { if (timer.current) clearTimeout(timer.current) }
  }, [])
  let registry
  try { registry = buildRegistry(plugins) }
  catch { return <div role="alert" className="panel-error">功能加载失败，请收起后重试。</div> }
  const plugin = registry.find((p) => p.id === pluginId)
  const api = createShellApi(registry, {}, (message) => {
    setToast(message)
    if (timer.current) clearTimeout(timer.current)
    timer.current = setTimeout(() => setToast(''), 2600)
  }, { openPanel: onOpen, closePanel: onClose })
  const Panel = plugin?.Panel
  return (
    <section className="pet-panel" aria-label={plugin?.name ?? '功能'} onKeyDown={(e) => {
      if (e.key === 'Escape') { e.stopPropagation(); void onClose() }
    }}>
      <header className="pet-panel__header">
        <h1>{plugin?.name ?? '功能不可用'}</h1>
        <button ref={closeButton} className="icon-button" type="button" aria-label="收起待办" onClick={() => void onClose()}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" /></svg>
        </button>
      </header>
      <div className="pet-panel__content">
        {Panel && plugin ? <PanelErrorBoundary key={plugin.id}><Panel api={api} pluginId={plugin.id} /></PanelErrorBoundary>
          : <p role="alert" className="panel-error">此功能不存在或已禁用。</p>}
      </div>
      {toast && <div className="panel-toast" role="status">{toast}</div>}
    </section>
  )
}
