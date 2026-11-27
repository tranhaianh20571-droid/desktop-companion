import { useCallback, useEffect, useState } from 'react'
import { SeaAmbient } from '@/components/SeaAmbient'
import { pluginApi, type PluginInfo, type StoreEntry } from '@/shell/pluginApi'
import './pluginStore.css'

type Tab = 'installed' | 'store'

function sourceLabel(plugin: PluginInfo): string {
  if (plugin.source === 'official') return '官方收录'
  if (plugin.source === 'local') return '本地安装 · 未验证'
  return plugin.source || '未知来源'
}

function sourceTone(plugin: PluginInfo): string {
  return plugin.source === 'official' ? 'ok' : 'warn'
}

export function PluginStoreView() {
  const [tab, setTab] = useState<Tab>('installed')
  const [installed, setInstalled] = useState<PluginInfo[]>([])
  const [catalog, setCatalog] = useState<StoreEntry[]>([])
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [zipPath, setZipPath] = useState('')
  const [confirming, setConfirming] = useState('')

  const refresh = useCallback(async () => {
    setError('')
    try {
      const [nextInstalled, nextCatalog] = await Promise.all([
        pluginApi.list(),
        pluginApi.catalog(),
      ])
      setInstalled(nextInstalled)
      setCatalog(nextCatalog)
    } catch (reason) {
      setError(`读取插件失败：${String(reason)}`)
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => { void refresh() }, [refresh])

  const flash = (message: string) => {
    setNotice(message)
    window.setTimeout(() => setNotice(''), 2800)
  }

  const openPlugin = async (plugin: PluginInfo) => {
    const windowId = plugin.defaultWindow ?? plugin.windowIds[0]
    if (!windowId) {
      setError('这个插件没有可打开的窗口。')
      return
    }
    setBusy(`open:${plugin.id}`)
    setError('')
    try {
      await pluginApi.open(plugin.id, windowId)
      await refresh()
    } catch (reason) {
      setError(`打开插件失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const installOfficial = async (entry: StoreEntry) => {
    setBusy(`install:${entry.id}`)
    setError('')
    try {
      await pluginApi.installOfficial(entry.id)
      await refresh()
      flash(`${entry.name} 已安装。`)
      setTab('installed')
    } catch (reason) {
      setError(`安装失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const installLocal = async () => {
    const path = zipPath.trim()
    if (!path) return
    setBusy('install:local')
    setError('')
    try {
      const plugin = await pluginApi.installLocal(path)
      setZipPath('')
      await refresh()
      flash(`${plugin.name} 已从本地 zip 安装。`)
      setTab('installed')
    } catch (reason) {
      setError(`本地安装失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const uninstall = async (plugin: PluginInfo) => {
    if (confirming !== plugin.id) {
      setConfirming(plugin.id)
      window.setTimeout(() => setConfirming((current) => (current === plugin.id ? '' : current)), 4000)
      return
    }
    setConfirming('')
    setBusy(`remove:${plugin.id}`)
    setError('')
    try {
      await pluginApi.uninstall(plugin.id)
      await refresh()
      flash(`${plugin.name} 已卸载；插件数据保留在本机。`)
    } catch (reason) {
      setError(`卸载失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const rollback = async (plugin: PluginInfo) => {
    const key = `rollback:${plugin.id}`
    if (confirming !== key) {
      setConfirming(key)
      window.setTimeout(() => setConfirming((current) => (current === key ? '' : current)), 4000)
      return
    }
    setConfirming('')
    setBusy(key)
    setError('')
    try {
      const restored = await pluginApi.rollback(plugin.id)
      await refresh()
      flash(`${plugin.name} 已回滚到 v${restored.version}。`)
    } catch (reason) {
      setError(`回滚失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const installedById = new Map(installed.map((plugin) => [plugin.id, plugin]))

  return (
    <div className="ps-root">
      <div className="ps-waves" aria-hidden="true"><span /><span /><span /></div>
      <SeaAmbient />
      <header className="ps-head">
        <div className="ps-brand">
          <span className="ps-mark" aria-hidden="true"><i /><i /><i /></span>
          <div>
            <h1>插件</h1>
            <p>官方收录与本地安装 · 数据留在本机</p>
          </div>
        </div>
        <div className="ps-head-actions">
          <span className="ps-count">{installed.length} 个已安装</span>
          <button type="button" className="ps-ghost" onClick={() => { void refresh() }} disabled={loading || !!busy}>
            刷新
          </button>
        </div>
      </header>

      <nav className="ps-tabs" role="tablist" aria-label="插件">
        <button type="button" className={tab === 'installed' ? 'active' : ''} role="tab"
          aria-selected={tab === 'installed'} onClick={() => setTab('installed')}>
          已安装 <span>{installed.length}</span>
        </button>
        <button type="button" className={tab === 'store' ? 'active' : ''} role="tab"
          aria-selected={tab === 'store'} onClick={() => setTab('store')}>
          插件商店 <span>{catalog.length}</span>
        </button>
      </nav>

      {error && <p className="ps-error" role="alert">{error}</p>}
      {notice && <p className="ps-notice" role="status">{notice}</p>}

      <main className="ps-main">
        {loading && <div className="ps-empty">正在读取插件…</div>}

        {!loading && tab === 'installed' && (
          installed.length === 0 ? (
            <div className="ps-empty">
              <span className="ps-empty-mark" aria-hidden="true">＋</span>
              <h2>还没有安装插件</h2>
              <p>去插件商店安装「待办」，或者从本地 zip 安装自己信任的插件。</p>
              <button type="button" className="ps-primary" onClick={() => setTab('store')}>打开插件商店</button>
            </div>
          ) : (
            <div className="ps-grid">
              {installed.map((plugin) => (
                <article className="ps-card" key={plugin.id}>
                  <div className="ps-card-head">
                    <div>
                      <h2>{plugin.menuLabel || plugin.name}</h2>
                      <p className="ps-id">{plugin.id}</p>
                    </div>
                    <span className={`ps-badge ${sourceTone(plugin)}`}>{sourceLabel(plugin)}</span>
                  </div>
                  <div className="ps-meta">
                    <span className="ps-tag">v{plugin.version}</span>
                    {plugin.hasSidecar && <span className="ps-tag sidecar">含本机程序</span>}
                    <span className="ps-tag">{plugin.windowIds.length} 个窗口</span>
                  </div>
                  <div className="ps-actions">
                    <button type="button" className="ps-primary" disabled={!!busy}
                      onClick={() => { void openPlugin(plugin) }}>
                      {busy === `open:${plugin.id}` ? '打开中…' : '打开'}
                    </button>
                    {plugin.previousVersion && (
                      <button type="button" className="ps-ghost" disabled={!!busy}
                        onClick={() => { void rollback(plugin) }}>
                        {busy === `rollback:${plugin.id}`
                          ? '回滚中…'
                          : confirming === `rollback:${plugin.id}`
                            ? `确认回滚到 v${plugin.previousVersion}`
                            : `回滚到 v${plugin.previousVersion}`}
                      </button>
                    )}
                    <button type="button" className={`ps-danger${confirming === plugin.id ? ' confirming' : ''}`}
                      disabled={!!busy} onClick={() => { void uninstall(plugin) }}>
                      {busy === `remove:${plugin.id}` ? '卸载中…' : confirming === plugin.id ? '再点一次确认卸载' : '卸载'}
                    </button>
                  </div>
                  {plugin.previousVersion && (
                    <p className="ps-footnote">上一版本 v{plugin.previousVersion} 仍在本机，可回滚；切换后不合并数据。</p>
                  )}
                  <p className="ps-footnote">卸载只移除程序版本，插件数据保留在本机；重装后可继续使用。</p>
                </article>
              ))}
            </div>
          )
        )}

        {!loading && tab === 'store' && (
          <>
            <div className="ps-grid">
              {catalog.map((entry) => {
                const current = installedById.get(entry.id)
                return (
                  <article className="ps-card ps-card--store" key={entry.id}>
                    <div className="ps-card-head">
                      <div>
                        <h2>{entry.name}</h2>
                        <p className="ps-id">{entry.id}</p>
                      </div>
                      <span className="ps-badge ok">官方收录</span>
                    </div>
                    <p className="ps-summary">{entry.summary}</p>
                    <div className="ps-meta">
                      <span className="ps-tag">v{entry.version}</span>
                      <span className="ps-tag">官方收录 ≠ 安全审计</span>
                    </div>
                    <ul className="ps-perms">
                      {entry.permissions.map((permission) => <li key={permission}>{permission}</li>)}
                    </ul>
                    <div className="ps-actions">
                      {current ? (
                        current.version === entry.version ? (
                          <>
                            <span className="ps-installed">已安装 v{current.version}</span>
                            <button type="button" className="ps-primary" disabled={!!busy}
                              onClick={() => { void openPlugin(current) }}>打开</button>
                          </>
                        ) : (
                          <>
                            <span className="ps-installed">当前 v{current.version}</span>
                            <button type="button" className="ps-primary" disabled={!!busy}
                              onClick={() => { void installOfficial(entry) }}>
                              {busy === `install:${entry.id}` ? '更新中…' : `更新到 v${entry.version}`}
                            </button>
                          </>
                        )
                      ) : (
                        <button type="button" className="ps-primary" disabled={!!busy}
                          onClick={() => { void installOfficial(entry) }}>
                          {busy === `install:${entry.id}` ? '安装中…' : '安装'}
                        </button>
                      )}
                    </div>
                  </article>
                )
              })}
            </div>

            <section className="ps-local" aria-labelledby="ps-local-title">
              <div>
                <h2 id="ps-local-title">从本地 zip 安装</h2>
                <p>适用于自己构建或信任的第三方插件。本地插件标记为未验证，不自动更新，也不会进入官方商店。</p>
              </div>
              <div className="ps-local-row">
                <input value={zipPath} onChange={(event) => setZipPath(event.target.value)}
                  placeholder="C:\path\to\plugin.zip" aria-label="本地插件 zip 路径" spellCheck={false} />
                <button type="button" className="ps-primary" disabled={!zipPath.trim() || !!busy}
                  onClick={() => { void installLocal() }}>
                  {busy === 'install:local' ? '安装中…' : '安装 zip'}
                </button>
              </div>
              <p className="ps-warning">本地插件未验证；含 sidecar 的插件会以当前用户权限运行。只安装你信任的来源。</p>
            </section>
          </>
        )}
      </main>

      <footer className="ps-footer">
        插件窗口独立于桌宠主界面 · 卸载保留数据 · 旧群务台安装不受影响
      </footer>
    </div>
  )
}
