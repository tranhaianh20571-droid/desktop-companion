import { useCallback, useEffect, useState } from 'react'
import { SeaAmbient } from '@/components/SeaAmbient'
import { pluginApi, type PluginInfo, type StoreCatalog, type StoreEntry } from '@/shell/pluginApi'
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

function sizeLabel(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`
  return `${Math.max(1, Math.round(bytes / 1024))} KiB`
}

export function PluginStoreView() {
  const [tab, setTab] = useState<Tab>('installed')
  const [installed, setInstalled] = useState<PluginInfo[]>([])
  const [catalog, setCatalog] = useState<StoreCatalog>({ problems: [], entries: [] })
  const [catalogWarning, setCatalogWarning] = useState('')
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [zipPath, setZipPath] = useState('')
  const [confirming, setConfirming] = useState('')

  const refresh = useCallback(async () => {
    setError('')
    setCatalogWarning('')
    const [installedResult, catalogResult] = await Promise.allSettled([
      pluginApi.list(),
      pluginApi.catalog(),
    ])
    if (installedResult.status === 'fulfilled') setInstalled(installedResult.value)
    else setError(`读取已安装插件失败：${String(installedResult.reason)}`)
    if (catalogResult.status === 'fulfilled') {
      setCatalog(catalogResult.value)
      if (catalogResult.value.error) setCatalogWarning(catalogResult.value.error)
    } else {
      setCatalog({ problems: [], entries: [] })
      setCatalogWarning(`读取插件商店失败：${String(catalogResult.reason)}`)
    }
    setLoading(false)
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
    const key = `install:${entry.id}:${entry.version}`
    if (confirming !== key) {
      setConfirming(key)
      window.setTimeout(() => setConfirming((current) => (current === key ? '' : current)), 4000)
      return
    }
    setConfirming('')
    setBusy(`install:${entry.id}`)
    setError('')
    try {
      await pluginApi.installOfficial(entry.zipPath)
      await refresh()
      flash(`${entry.name} 已安装 v${entry.version}。`)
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
          插件商店 <span>{catalog.entries.length}</span>
        </button>
      </nav>

      {error && <p className="ps-error" role="alert">{error}</p>}
      {catalogWarning && <p className="ps-notice ps-notice--warn" role="status">插件目录：{catalogWarning}</p>}
      {catalog.problems.map((problem) => <p className="ps-notice ps-notice--warn" role="status" key={problem}>跳过 {problem}</p>)}
      {notice && <p className="ps-notice" role="status">{notice}</p>}

      <main className="ps-main">
        {loading && <div className="ps-empty">正在读取插件…</div>}

        {!loading && tab === 'installed' && (
          installed.length === 0 ? (
            <div className="ps-empty">
              <span className="ps-empty-mark" aria-hidden="true">＋</span>
              <h2>还没有安装插件</h2>
              <p>去插件商店安装可用插件，或者从本地 zip 安装自己信任的插件。</p>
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
                    {plugin.integrity === 'modified' && <span className="ps-tag sidecar">文件已修改，需重装</span>}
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
            {catalog.entries.length === 0 ? (
              <div className="ps-empty">
                <span className="ps-empty-mark" aria-hidden="true">＋</span>
                <h2>没有可安装的插件</h2>
                <p>
                  {catalog.error
                    ? '官方目录不可用；仍可在下方从本地 zip 安装。'
                    : '把插件 zip 与同名 .sig 放进官方目录后刷新。'}
                </p>
              </div>
            ) : (
              <div className="ps-grid">
                {catalog.entries.map((entry) => {
                  const current = installedById.get(entry.id)
                  const confirmKey = `install:${entry.id}:${entry.version}`
                  const pending = busy === `install:${entry.id}`
                  return (
                    <article className="ps-card ps-card--store" key={entry.zipPath}>
                      <div className="ps-card-head">
                        <div>
                          <h2>{entry.name}</h2>
                          <p className="ps-id">{entry.id}</p>
                        </div>
                        <span className={`ps-badge ${entry.verified ? 'ok' : 'warn'}`}>
                          {entry.verified ? '签名已验证' : '未验证'}
                        </span>
                      </div>
                      <div className="ps-meta">
                        <span className="ps-tag">v{entry.version}</span>
                        <span className="ps-tag">{sizeLabel(entry.sizeBytes)}</span>
                        <span className="ps-tag">sha256 {entry.sha256.slice(0, 12)}</span>
                        {entry.hasSidecar && <span className="ps-tag sidecar">含本机程序</span>}
                      </div>
                      {entry.permissions.length > 0 && (
                        <ul className="ps-perms">
                          {entry.permissions.map((permission) => <li key={permission}>{permission}</li>)}
                        </ul>
                      )}
                      <div className="ps-actions">
                        {entry.action === 'same' && current && entry.verified ? (
                          <>
                            <span className="ps-installed">已安装 v{current.version}</span>
                            <button type="button" className="ps-primary" disabled={!!busy}
                              onClick={() => { void openPlugin(current) }}>打开</button>
                          </>
                        ) : entry.action === 'downgrade' ? (
                          <span className="ps-installed">{entry.reason ?? '已安装更高版本'}</span>
                        ) : (
                          <button type="button" className="ps-primary"
                            disabled={!!busy || !entry.installable}
                            title={entry.installable ? undefined : entry.reason ?? '这个包不可安装'}
                            onClick={() => { void installOfficial(entry) }}>
                            {pending
                              ? '安装中…'
                              : !entry.verified
                                ? '签名未通过，不能安装'
                                : !entry.compatible
                                  ? '与当前桌宠不兼容'
                                  : confirming === confirmKey
                                    ? `确认${entry.action === 'update' ? '更新' : entry.action === 'repair' ? '重装' : '安装'}并读取包内清单`
                                    : entry.action === 'update'
                                      ? `更新到 v${entry.version}`
                                      : entry.action === 'repair'
                                        ? '修复安装'
                                        : '安装'}
                          </button>
                        )}
                      </div>
                      {entry.reason && entry.action !== 'downgrade' && <p className="ps-footnote">{entry.reason}</p>}
                    </article>
                  )
                })}
              </div>
            )}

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
