import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from 'react'
import { pluginApi, type PluginInfo, type StoreCatalog, type StoreEntry } from '@/shell/pluginApi'
import './pluginStore.css'

type Tab = 'installed' | 'store'
type IconName =
  | 'plug'
  | 'grid'
  | 'store'
  | 'package'
  | 'wave'
  | 'shield'
  | 'shield-x'
  | 'refresh'
  | 'open'
  | 'more'
  | 'history'
  | 'trash'
  | 'lock'
  | 'download'
  | 'check'
  | 'help'
  | 'database'
  | 'window'
  | 'chip'
  | 'arrow'

const ICON_SPRITE = (
  <svg className="sprite" aria-hidden="true" focusable="false">
    <symbol id="ps-plug" viewBox="0 0 24 24">
      <path d="M6.9 8.2h10.2v3.1a5.1 5.1 0 0 1-10.2 0z" fill="currentColor" stroke="none" />
      <path d="M9 3.6v4.4M15 3.6v4.4" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <path d="M12 16.4v4.3" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </symbol>
    <symbol id="ps-grid" viewBox="0 0 24 24">
      <rect x="4" y="4" width="6.6" height="6.6" rx="1.6" />
      <rect x="13.4" y="4" width="6.6" height="6.6" rx="1.6" />
      <rect x="4" y="13.4" width="6.6" height="6.6" rx="1.6" />
      <rect x="13.4" y="13.4" width="6.6" height="6.6" rx="1.6" />
    </symbol>
    <symbol id="ps-store" viewBox="0 0 24 24">
      <path d="M4 9.3h16l-1.3-5.1A1.9 1.9 0 0 0 16.8 3H7.2a1.9 1.9 0 0 0-1.9 1.2z" />
      <path d="M5.2 9.3V19a2 2 0 0 0 2 2h9.6a2 2 0 0 0 2-2V9.3" />
      <path d="M9.6 21v-5.4h4.8V21" />
    </symbol>
    <symbol id="ps-package" viewBox="0 0 24 24">
      <path d="M12 3.4 19.5 7.7v8.6L12 20.6 4.5 16.3V7.7z" />
      <path d="M4.5 7.7 12 12l7.5-4.3M12 12v8.6" />
    </symbol>
    <symbol id="ps-wave" viewBox="0 0 24 24">
      <path d="M2.5 9c2 0 2.6-1.2 4.4-1.2S9.4 9 11.4 9s2.6-1.2 4.4-1.2S18.4 9 21.5 9" />
      <path d="M2.5 14c2 0 2.6-1.2 4.4-1.2S9.4 14 11.4 14s2.6-1.2 4.4-1.2S18.4 14 21.5 14" />
    </symbol>
    <symbol id="ps-shield" viewBox="0 0 24 24">
      <path d="M12 3.2 19 6v5.1c0 4.3-2.8 7.6-7 9.4-4.2-1.8-7-5.1-7-9.4V6z" />
      <path d="m8.7 12.1 2.2 2.2 4.4-4.5" />
    </symbol>
    <symbol id="ps-shield-x" viewBox="0 0 24 24">
      <path d="M12 3.2 19 6v5.1c0 4.3-2.8 7.6-7 9.4-4.2-1.8-7-5.1-7-9.4V6z" />
      <path d="m9.6 9.6 4.8 4.8M14.4 9.6l-4.8 4.8" />
    </symbol>
    <symbol id="ps-refresh" viewBox="0 0 24 24">
      <path d="M20 12a8 8 0 1 1-2.4-5.7" />
      <path d="M20 4.2v4.6h-4.6" />
    </symbol>
    <symbol id="ps-open" viewBox="0 0 24 24">
      <path d="M14 4.5h5.5V10" />
      <path d="M19.5 4.5 11 13" />
      <path d="M18.5 14v4.5a1.5 1.5 0 0 1-1.5 1.5H5.5A1.5 1.5 0 0 1 4 18.5V7a1.5 1.5 0 0 1 1.5-1.5H10" />
    </symbol>
    <symbol id="ps-more" viewBox="0 0 24 24">
      <circle cx="6" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="18" cy="12" r="1.5" fill="currentColor" stroke="none" />
    </symbol>
    <symbol id="ps-history" viewBox="0 0 24 24">
      <path d="M4.2 12a7.8 7.8 0 1 0 2.3-5.5" />
      <path d="M4.2 4.4v4.4h4.4" />
      <path d="M12 8.2v4.2l2.8 1.7" />
    </symbol>
    <symbol id="ps-trash" viewBox="0 0 24 24">
      <path d="M4.5 7h15" />
      <path d="M9.5 7V5.2A1.2 1.2 0 0 1 10.7 4h2.6a1.2 1.2 0 0 1 1.2 1.2V7" />
      <path d="M6.5 7l.8 12a1.5 1.5 0 0 0 1.5 1.4h6.4a1.5 1.5 0 0 0 1.5-1.4L17.5 7" />
      <path d="M10.2 11v5.5M13.8 11v5.5" />
    </symbol>
    <symbol id="ps-lock" viewBox="0 0 24 24">
      <rect x="5" y="10" width="14" height="10" rx="2.4" />
      <path d="M8.2 10V7.6a3.8 3.8 0 0 1 7.6 0V10" />
    </symbol>
    <symbol id="ps-download" viewBox="0 0 24 24">
      <path d="M12 4v10.5" />
      <path d="m7.8 10.6 4.2 4.2 4.2-4.2" />
      <path d="M5 19.5h14" />
    </symbol>
    <symbol id="ps-check" viewBox="0 0 24 24">
      <path d="m5 12.4 4.6 4.6L19 6.6" />
    </symbol>
    <symbol id="ps-help" viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="8.6" />
      <path d="M9.7 9.5a2.4 2.4 0 1 1 3.5 2.1c-.8.5-1.2 1-1.2 1.9" />
      <circle cx="12" cy="16.8" r=".9" fill="currentColor" stroke="none" />
    </symbol>
    <symbol id="ps-database" viewBox="0 0 24 24">
      <ellipse cx="12" cy="6" rx="7" ry="3" />
      <path d="M5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6" />
      <path d="M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3" />
    </symbol>
    <symbol id="ps-window" viewBox="0 0 24 24">
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
      <path d="M3.5 9h17" />
      <circle cx="6.6" cy="6.8" r=".55" fill="currentColor" stroke="none" />
    </symbol>
    <symbol id="ps-chip" viewBox="0 0 24 24">
      <rect x="7" y="7" width="10" height="10" rx="2.4" />
      <path d="M10 3.5v3M14 3.5v3M10 17.5v3M14 17.5v3M3.5 10h3M3.5 14h3M17.5 10h3M17.5 14h3" />
    </symbol>
    <symbol id="ps-arrow" viewBox="0 0 24 24">
      <path d="M5 12h13" />
      <path d="m13 6 6 6-6 6" />
    </symbol>
  </svg>
)

function Icon({ name, className = 'icon' }: { name: IconName; className?: string }) {
  return (
    <svg className={className} aria-hidden="true">
      <use href={`#ps-${name}`} />
    </svg>
  )
}

function Chip({ kind, icon, children }: { kind: string; icon: IconName; children: ReactNode }) {
  return (
    <span className={`chip chip--${kind}`}>
      <Icon name={icon} />
      {children}
    </span>
  )
}

function sizeLabel(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`
  return `${Math.max(1, Math.round(bytes / 1024))} KiB`
}

function formatDate(ms: number): string {
  const normalized = ms > 0 && ms < 1e12 ? ms * 1000 : ms
  const date = new Date(normalized)
  if (Number.isNaN(date.getTime())) return ''
  const month = String(date.getMonth() + 1).padStart(2, '0')
  const day = String(date.getDate()).padStart(2, '0')
  return `${date.getFullYear()}-${month}-${day}`
}

function installedCaps(plugin: PluginInfo): string[] {
  const caps: string[] = []
  if (plugin.hasSidecar) caps.push('本机程序')
  if (plugin.windowIds.length) caps.push(`${plugin.windowIds.length} 个窗口`)
  if (plugin.settingsEntries.length) caps.push(`设置页 ${plugin.settingsEntries.length} 行`)
  if (plugin.menuLabel) caps.push('菜单项')
  return caps
}

function installedSummary(plugin: PluginInfo): string {
  const items = [
    plugin.windowIds.length ? `${plugin.windowIds.length} 个窗口` : '',
    plugin.settingsEntries.length ? `设置页 ${plugin.settingsEntries.length} 行` : '',
    plugin.menuLabel ? '菜单项' : '',
  ].filter(Boolean)
  return items.join(' · ') || '独立插件'
}

function storeSummary(entry: StoreEntry): string {
  const items = entry.permissions.filter((item) => !/本机程序|sidecar/i.test(item))
  if (items.length) return items.join(' · ')
  return entry.windowIds.length ? `${entry.windowIds.length} 个窗口` : '独立插件'
}

function integrityLabel(integrity: string): string {
  if (integrity === 'ok') return '文件完整'
  if (integrity === 'modified') return '文件已修改'
  return '未核对'
}

function installedSource(plugin: PluginInfo): string {
  if (plugin.source === 'official') return '官方签名'
  if (plugin.source === 'local') return '本地安装'
  return '未知来源'
}

type PeekProps = {
  id: string
  variant: 'installed' | 'store'
  plugin?: PluginInfo
  entry?: StoreEntry
  note: string
  onEnter: () => void
  onLeave: () => void
}

function Peek({ id, variant, plugin, entry, note, onEnter, onLeave }: PeekProps) {
  const store = variant === 'store'
  const name = store ? entry!.name : plugin!.name
  const verified = store ? Boolean(entry!.verified) : plugin!.source === 'official'
  const local = !store && plugin!.source === 'local'
  const source = store ? '官方目录' : local ? '本地 zip · 未签名' : '官方收录'
  const version = store ? entry!.version : plugin!.version
  const size = store ? sizeLabel(entry!.sizeBytes) : ''
  const date = !store && plugin!.installedAt ? formatDate(plugin!.installedAt) : ''
  const previous = store ? entry!.installedVersion : plugin!.previousVersion
  const sha = store ? `${entry!.sha256.slice(0, 12)}…` : ''
  const caps = store ? entry!.permissions : installedCaps(plugin!)
  const integrity = !store ? integrityLabel(plugin!.integrity) : ''
  const compatible = store ? entry!.compatible : plugin!.compatible
  const sub = verified
    ? store
      ? '官方目录 · SHA-256 与清单一致'
      : '官方收录 · 已签名'
    : local
      ? '本地 zip · 未签名 · 不自动更新'
      : '官方目录 · 未签名 · 不会安装'

  return (
    <div
      className="peek"
      id={id}
      role="dialog"
      aria-label={`${name} 的包详情`}
      onMouseEnter={onEnter}
      onMouseLeave={onLeave}
    >
      <div className="peek__head">
        <span className={`peek__icon${verified ? '' : ' peek__icon--bad'}`}>
          <Icon name={verified ? 'shield' : 'shield-x'} />
        </span>
        <div className="peek__title">
          <strong>{verified ? '官方签名包' : local ? '本地安装的插件' : '签名未通过'}</strong>
          <span className={verified ? '' : 'bad'}>{sub}</span>
        </div>
      </div>
      <div className="peek__rows">
        <div className="peek__row">
          <dt>包 ID</dt>
          <dd className="mono">{store ? entry!.id : plugin!.id}</dd>
        </div>
        <div className="peek__row">
          <dt>版本</dt>
          <dd className="mono">
            v{version}
            {size ? ` · ${size}` : ''}
            {date ? ` · 安装于 ${date}` : ''}
            {previous ? ` · 上一版 v${previous}` : ''}
          </dd>
        </div>
        {store && (
          <div className="peek__row">
            <dt>SHA-256</dt>
            <dd className="mono">{sha}</dd>
          </div>
        )}
        <div className="peek__row">
          <dt>来源</dt>
          <dd>{source}</dd>
        </div>
        {!store && (
          <div className="peek__row">
            <dt>完整性</dt>
            <dd>{integrity}</dd>
          </div>
        )}
        <div className="peek__row">
          <dt>能力</dt>
          <dd>
            <span className="peek__perms">
              {caps.map((item) => <span key={item}>{item}</span>)}
            </span>
          </dd>
        </div>
        {!compatible && (
          <div className="peek__row">
            <dt>兼容性</dt>
            <dd>与当前桌宠不兼容</dd>
          </div>
        )}
      </div>
      <p className="peek__note">{note}</p>
    </div>
  )
}

type MenuProps = {
  plugin: PluginInfo
  busy: boolean
  onViewDetails: () => void
  onAskRollback: () => void
  onAskUninstall: () => void
  onCancel: () => void
  onUninstall: () => void
  onRollback: () => void
}

function MoreMenu({
  plugin,
  busy,
  onViewDetails,
  onAskRollback,
  onAskUninstall,
  onCancel,
  onUninstall,
  onRollback,
}: MenuProps) {
  return (
    <div className="menu" role="menu">
      <div className="menu__page menu__page--actions">
        <button type="button" role="menuitem" onClick={onViewDetails}>
          <Icon name="help" />
          查看包详情
        </button>
        {plugin.previousVersion && (
          <button type="button" role="menuitem" onClick={onAskRollback}>
            <Icon name="history" />
            回滚到 v{plugin.previousVersion}
          </button>
        )}
        <div className="menu__sep" />
        <button className="danger" type="button" role="menuitem" onClick={onAskUninstall}>
          <Icon name="trash" />
          卸载插件
        </button>
      </div>
      <div className="menu__page menu__page--uninstall">
        <div className="menu__confirm">
          <strong>卸载 {plugin.name}？</strong>
          <p>只移除程序，插件数据保留在本机。</p>
          <div className="menu__row">
            <button className="btn btn--quiet" type="button" onClick={onCancel}>取消</button>
            <button className="btn btn--danger" type="button" disabled={busy} onClick={onUninstall}>卸载</button>
          </div>
        </div>
      </div>
      <div className="menu__page menu__page--rollback">
        <div className="menu__confirm">
          <strong>回滚到 v{plugin.previousVersion ?? ''}？</strong>
          <p>当前 v{plugin.version} 会留作可回滚版本，数据不合并。</p>
          <div className="menu__row">
            <button className="btn btn--quiet" type="button" onClick={onCancel}>取消</button>
            <button className="btn btn--danger" type="button" disabled={busy} onClick={onRollback}>回滚</button>
          </div>
        </div>
      </div>
    </div>
  )
}

export function PluginStoreView() {
  const [tab, setTab] = useState<Tab>('installed')
  const [installed, setInstalled] = useState<PluginInfo[]>([])
  const [catalog, setCatalog] = useState<StoreCatalog>({ problems: [], entries: [] })
  const [catalogWarning, setCatalogWarning] = useState('')
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState('')
  const [spinning, setSpinning] = useState(false)
  const [error, setError] = useState('')
  const [toast, setToast] = useState<{ message: string; kind: 'ok' | 'info' } | null>(null)
  const [zipPath, setZipPath] = useState('')
  const [armed, setArmed] = useState('')
  const [menuKey, setMenuKey] = useState<string | null>(null)
  const [menuConfirm, setMenuConfirm] = useState<'uninstall' | 'rollback' | null>(null)
  const [peekKey, setPeekKey] = useState<string | null>(null)
  const [pinnedKey, setPinnedKey] = useState<string | null>(null)
  const [upPeek, setUpPeek] = useState(false)

  const stageRef = useRef<HTMLDivElement>(null)
  const cardRefs = useRef(new Map<string, HTMLElement>())
  const armTimer = useRef(0)
  const toastTimer = useRef(0)
  const peekTimer = useRef(0)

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

  useEffect(() => {
    void refresh()
  }, [refresh])

  useEffect(() => () => {
    window.clearTimeout(armTimer.current)
    window.clearTimeout(toastTimer.current)
    window.clearTimeout(peekTimer.current)
  }, [])

  const flash = (message: string, kind: 'ok' | 'info' = 'ok') => {
    setToast({ message, kind })
    window.clearTimeout(toastTimer.current)
    toastTimer.current = window.setTimeout(() => setToast(null), 2700)
  }

  const closeTransient = useCallback(() => {
    setMenuKey(null)
    setMenuConfirm(null)
    setPeekKey(null)
    setPinnedKey(null)
  }, [])

  useEffect(() => {
    const onDocumentClick = (event: MouseEvent) => {
      const target = event.target as Element | null
      if (!target || typeof target.closest !== 'function') return
      if (!target.closest('.card__actions')) {
        setMenuKey(null)
        setMenuConfirm(null)
      }
      if (!target.closest('.peek') && !target.closest('.help') && !target.closest('.card__actions')) {
        setPeekKey(null)
        setPinnedKey(null)
      }
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      setMenuKey(null)
      setMenuConfirm(null)
      setPeekKey(null)
      setPinnedKey(null)
      const active = document.activeElement as HTMLElement | null
      active?.blur?.()
    }
    document.addEventListener('click', onDocumentClick)
    document.addEventListener('keydown', onKeyDown)
    return () => {
      document.removeEventListener('click', onDocumentClick)
      document.removeEventListener('keydown', onKeyDown)
    }
  }, [])

  useLayoutEffect(() => {
    if (!peekKey) {
      setUpPeek(false)
      return
    }
    const card = cardRefs.current.get(peekKey)
    const peek = card?.querySelector<HTMLElement>('.peek')
    const stage = stageRef.current
    if (!card || !peek || !stage) return
    const stageBottom = stage.getBoundingClientRect().bottom
    const peekTop = card.getBoundingClientRect().top + 44
    setUpPeek(stageBottom - peekTop < peek.offsetHeight + 12)
  }, [peekKey])

  const switchTab = (next: Tab) => {
    if (next === tab) return
    setTab(next)
    setArmed('')
    window.clearTimeout(armTimer.current)
    closeTransient()
  }

  const bindCard = (key: string) => (element: HTMLElement | null) => {
    if (element) cardRefs.current.set(key, element)
    else cardRefs.current.delete(key)
  }

  const openPeek = (key: string) => {
    window.clearTimeout(peekTimer.current)
    setPeekKey(key)
    if (pinnedKey !== key) setPinnedKey(null)
    setMenuKey(null)
    setMenuConfirm(null)
  }

  const scheduleClosePeek = (key: string) => {
    if (pinnedKey === key) return
    window.clearTimeout(peekTimer.current)
    peekTimer.current = window.setTimeout(() => {
      setPeekKey((current) => (current === key ? null : current))
    }, 140)
  }

  const togglePinPeek = (key: string) => {
    if (pinnedKey === key) {
      setPinnedKey(null)
      setPeekKey(null)
      return
    }
    setPeekKey(key)
    setPinnedKey(key)
    setMenuKey(null)
    setMenuConfirm(null)
  }

  const pinPeekFromMenu = (key: string) => {
    setMenuKey(null)
    setMenuConfirm(null)
    setPeekKey(key)
    setPinnedKey(key)
  }

  const toggleMenu = (key: string) => {
    if (menuKey === key) {
      setMenuKey(null)
      setMenuConfirm(null)
      return
    }
    setMenuKey(key)
    setMenuConfirm(null)
    setPeekKey(null)
    setPinnedKey(null)
  }

  const handleTabsKeyDown = (event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    const next: Tab = tab === 'installed' ? 'store' : 'installed'
    switchTab(next)
    window.requestAnimationFrame(() => {
      document.querySelector<HTMLButtonElement>(`.tab[data-tab="${next}"]`)?.focus()
    })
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
      flash(`已打开 ${plugin.name}。`, 'info')
    } catch (reason) {
      setError(`打开插件失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const installOfficial = async (entry: StoreEntry, key: string) => {
    if (busy) return
    if (armed !== key) {
      setArmed(key)
      window.clearTimeout(armTimer.current)
      armTimer.current = window.setTimeout(() => {
        setArmed((current) => (current === key ? '' : current))
      }, 4500)
      return
    }
    setArmed('')
    window.clearTimeout(armTimer.current)
    setBusy(`install:${key}`)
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

  const doUninstall = async (plugin: PluginInfo) => {
    setMenuKey(null)
    setMenuConfirm(null)
    setBusy(`remove:${plugin.id}`)
    setError('')
    try {
      await pluginApi.uninstall(plugin.id)
      await refresh()
      flash(`${plugin.name} 已卸载；插件数据保留在本机。`, 'info')
    } catch (reason) {
      setError(`卸载失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const doRollback = async (plugin: PluginInfo) => {
    if (!plugin.previousVersion) return
    setMenuKey(null)
    setMenuConfirm(null)
    setBusy(`rollback:${plugin.id}`)
    setError('')
    try {
      const restored = await pluginApi.rollback(plugin.id)
      await refresh()
      flash(`${restored.name} 已回滚到 v${restored.version}。`)
    } catch (reason) {
      setError(`回滚失败：${String(reason)}`)
    } finally {
      setBusy('')
    }
  }

  const refreshFromButton = async () => {
    setSpinning(true)
    await refresh()
    flash('已刷新插件目录。', 'info')
    window.setTimeout(() => setSpinning(false), 700)
  }

  const installedById = new Map(installed.map((plugin) => [plugin.id, plugin]))
  const showFacts = tab === 'installed' && !loading && installed.length >= 1 && installed.length <= 2
  const shelfHidden = tab === 'installed' && installed.length === 0
  const viewEmpty = !loading && (tab === 'installed' ? installed.length === 0 : catalog.entries.length === 0)

  const renderPeek = (
    key: string,
    variant: 'installed' | 'store',
    note: string,
    plugin?: PluginInfo,
    entry?: StoreEntry,
  ) => {
    if (peekKey !== key) return null
    return (
      <Peek
        id={`ps-peek-${key}`}
        variant={variant}
        plugin={plugin}
        entry={entry}
        note={note}
        onEnter={() => window.clearTimeout(peekTimer.current)}
        onLeave={() => scheduleClosePeek(key)}
      />
    )
  }

  const renderInstalledCard = (plugin: PluginInfo) => {
    const key = `installed:${plugin.id}`
    const openBusy = busy === `open:${plugin.id}`
    const removeBusy = busy === `remove:${plugin.id}`
    const rollbackBusy = busy === `rollback:${plugin.id}`
    const cardBusy = openBusy || removeBusy || rollbackBusy
    const official = plugin.source === 'official'
    const local = plugin.source === 'local'
    const modified = plugin.integrity === 'modified'
    const incompatible = plugin.compatible === false
    const menuOpen = menuKey === key
    const peekOpen = peekKey === key
    const peekNote = local
      ? '未签名包，不会自动更新，也不会进入官方商店。'
      : '卸载只移除程序，数据保留在本机；重装后可继续使用。'
    const installedDate = plugin.installedAt ? formatDate(plugin.installedAt) : ''

    return (
      <article
        className={`card${peekOpen ? ' is-peeking' : ''}${peekOpen && upPeek ? ' is-up' : ''}${menuOpen ? ' is-menu is-open' : ''}`}
        data-card={key}
        data-confirm={menuConfirm ?? 'actions'}
        key={key}
        ref={bindCard(key)}
      >
        <div className="card__art">
          <span className="card__art__glyph"><Icon name="plug" /></span>
        </div>
        <div className="card__body">
          <div className="card__title">
            <h2>{plugin.name}</h2>
            <Chip kind={official ? 'seal' : 'local'} icon={official ? 'shield' : 'package'}>
              {installedSource(plugin)}
            </Chip>
            {local && <Chip kind="bad" icon="shield-x">未验证</Chip>}
            {plugin.hasSidecar && <Chip kind="sidecar" icon="chip">含本机程序</Chip>}
            {modified && <Chip kind="bad" icon="shield-x">文件已修改，需重装</Chip>}
            {incompatible && <Chip kind="bad" icon="shield-x">与当前桌宠不兼容</Chip>}
          </div>
          <p className="card__summary">{installedSummary(plugin)}</p>
          <div className="card__meta">
            <span className="meta-ver">v{plugin.version}</span>
            <span className="meta-dot" />
            <span>{installedDate ? `安装于 ${installedDate}` : '本机已安装'}</span>
          </div>
        </div>
        <div className="card__actions">
          <button
            className="btn btn--primary"
            type="button"
            disabled={!!busy}
            onClick={() => { void openPlugin(plugin) }}
          >
            <Icon name="open" />
            {openBusy ? '打开中…' : '打开'}
          </button>
          <button
            className="iconbtn"
            type="button"
            aria-label="更多操作"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            data-tip="更多操作"
            onClick={() => toggleMenu(key)}
          >
            <Icon name="more" />
          </button>
          {menuOpen && (
            <MoreMenu
              plugin={plugin}
              busy={cardBusy}
              onViewDetails={() => pinPeekFromMenu(key)}
              onAskRollback={() => setMenuConfirm('rollback')}
              onAskUninstall={() => setMenuConfirm('uninstall')}
              onCancel={() => setMenuConfirm(null)}
              onUninstall={() => { void doUninstall(plugin) }}
              onRollback={() => { void doRollback(plugin) }}
            />
          )}
        </div>
        <button
          className="help"
          type="button"
          aria-label={`查看 ${plugin.name} 的包详情`}
          aria-expanded={peekOpen}
          aria-controls={`ps-peek-${key}`}
          onMouseEnter={() => openPeek(key)}
          onMouseLeave={() => scheduleClosePeek(key)}
          onFocus={() => openPeek(key)}
          onBlur={() => scheduleClosePeek(key)}
          onClick={() => togglePinPeek(key)}
        >
          <Icon name="help" />
        </button>
        {renderPeek(key, 'installed', peekNote, plugin)}
      </article>
    )
  }

  const renderStoreCard = (entry: StoreEntry, index: number) => {
    const key = `store:${index}`
    const current = installedById.get(entry.id)
    const isSame = Boolean(entry.action === 'same' && current && entry.verified)
    const blocked = !isSame && (!entry.verified || !entry.compatible || !entry.installable || entry.action === 'downgrade' || entry.action === 'blocked')
    const installBusy = busy === `install:${key}`
    const isArmed = armed === key
    const menuOpen = menuKey === key
    const peekOpen = peekKey === key
    const note = isSame
      ? `已安装 v${current?.version ?? entry.version}；卸载后数据仍在本机。`
      : !entry.verified
        ? entry.reason ?? '未安装：签名与包内清单不一致，宿主拒绝读取。'
        : entry.action === 'downgrade' || entry.action === 'blocked' || !entry.installable
          ? entry.reason ?? '这个包不能安装。'
          : '安装前会读取包内清单，并校验签名。'

    let actions: ReactNode
    if (isSame && current) {
      actions = (
        <>
          <span className="installed-chip"><Icon name="check" />已安装</span>
          <button
            className="btn btn--soft"
            type="button"
            disabled={!!busy}
            onClick={() => { void openPlugin(current) }}
          >
            <Icon name="open" />
            {busy === `open:${current.id}` ? '打开中…' : '打开'}
          </button>
        </>
      )
    } else if (blocked) {
      const label = !entry.verified
        ? '签名未通过，不能安装'
        : !entry.compatible
          ? '与当前桌宠不兼容'
          : '不能安装'
      actions = (
        <button className="btn btn--blocked" type="button" disabled>
          <Icon name="lock" />
          {label}
        </button>
      )
    } else {
      const label = installBusy
        ? '安装中…'
        : isArmed
          ? entry.action === 'update'
            ? '确认更新'
            : entry.action === 'repair'
              ? '确认重装'
              : '确认安装'
          : entry.action === 'update'
            ? `更新到 v${entry.version}`
            : entry.action === 'repair'
              ? '修复安装'
              : `安装 v${entry.version}`
      actions = (
        <button
          className={`btn btn--primary${isArmed ? ' btn--armed' : ''}${installBusy ? ' is-busy' : ''}`}
          type="button"
          disabled={!!busy}
          onClick={() => { void installOfficial(entry, key) }}
        >
          <Icon name={isArmed ? 'check' : entry.action === 'update' ? 'arrow' : 'download'} />
          {label}
        </button>
      )
    }

    return (
      <article
        className={`card${blocked ? ' card--blocked' : ''}${peekOpen ? ' is-peeking' : ''}${peekOpen && upPeek ? ' is-up' : ''}${menuOpen ? ' is-open' : ''}`}
        data-card={key}
        key={key}
        ref={bindCard(key)}
      >
        <div className="card__art">
          <span className="card__art__glyph"><Icon name="plug" /></span>
        </div>
        <div className="card__body">
          <div className="card__title">
            <h2>{entry.name}</h2>
            {entry.verified && <Chip kind="seal" icon="shield">官方签名</Chip>}
            {entry.hasSidecar && <Chip kind="sidecar" icon="chip">含本机程序</Chip>}
          </div>
          <p className="card__summary">{storeSummary(entry)}</p>
          <div className="card__meta">
            <span className="meta-ver">v{entry.version}</span>
            <span className="meta-dot" />
            <span>{sizeLabel(entry.sizeBytes)}</span>
          </div>
          {entry.reason && blocked && <p className="card__reason">{entry.reason}</p>}
        </div>
        <div className="card__actions">{actions}</div>
        <button
          className="help"
          type="button"
          aria-label={`查看 ${entry.name} 的包详情`}
          aria-expanded={peekOpen}
          aria-controls={`ps-peek-${key}`}
          onMouseEnter={() => openPeek(key)}
          onMouseLeave={() => scheduleClosePeek(key)}
          onFocus={() => openPeek(key)}
          onBlur={() => scheduleClosePeek(key)}
          onClick={() => togglePinPeek(key)}
        >
          <Icon name="help" />
        </button>
        {renderPeek(key, 'store', note, undefined, entry)}
      </article>
    )
  }

  const installedCount = installed.length
  const storeCount = catalog.entries.length

  return (
    <div className="ps-root">
      {ICON_SPRITE}
      <div className="stage" ref={stageRef}>
        <div className="ps-shell">
          <header className="hero">
            <div className="hero__top">
              <div className="brand">
                <h1>插件</h1>
                <p>官方签名收录 · 数据留在本机</p>
              </div>
              <div className="hero__tools">
                <button
                  className="count-pill"
                  type="button"
                  aria-label="查看已安装插件"
                  onClick={() => switchTab('installed')}
                >
                  <strong>{installedCount}</strong>
                  <span>已安装</span>
                </button>
                <button
                  className={`halo-btn${spinning ? ' is-spinning' : ''}`}
                  type="button"
                  aria-label="刷新插件目录"
                  data-tip="刷新目录"
                  disabled={loading}
                  onClick={() => { void refreshFromButton() }}
                >
                  <Icon name="refresh" />
                </button>
              </div>
            </div>
            <div className="hero__bubbles" aria-hidden="true">
              <i /><i /><i /><i /><i /><i /><i />
            </div>
          </header>

          <nav className="tabs" role="tablist" aria-label="插件视图" onKeyDown={handleTabsKeyDown}>
            <button
              className={`tab${tab === 'installed' ? ' is-on' : ''}`}
              type="button"
              role="tab"
              aria-selected={tab === 'installed'}
              aria-controls="ps-view"
              data-tab="installed"
              tabIndex={tab === 'installed' ? 0 : -1}
              onClick={() => switchTab('installed')}
            >
              <Icon name="grid" />
              已安装
              <span className="tab__count">{installedCount}</span>
            </button>
            <button
              className={`tab${tab === 'store' ? ' is-on' : ''}`}
              type="button"
              role="tab"
              aria-selected={tab === 'store'}
              aria-controls="ps-view"
              data-tab="store"
              tabIndex={tab === 'store' ? 0 : -1}
              onClick={() => switchTab('store')}
            >
              <Icon name="store" />
              插件商店
              <span className="tab__count">{storeCount}</span>
            </button>
          </nav>

          <div className="main">
            <div className="shelf-head" hidden={shelfHidden}>
              <div className="shelf-head__label">
                <Icon name="wave" />
                <span>{tab === 'installed' ? '本机插件' : '官方目录'}</span>
              </div>
              <div className="shelf-head__status">
                {tab === 'installed'
                  ? <><span className="dot dot--ok" />数据留在本机</>
                  : <>共 {storeCount} 个包</>}
              </div>
            </div>

            {(error || catalogWarning || catalog.problems.length > 0) && (
              <div className="alerts">
                {error && (
                  <p className="alert alert--error" role="alert">
                    <span className="alert__icon"><Icon name="shield-x" /></span>
                    {error}
                  </p>
                )}
                {catalogWarning && (
                  <p className="alert alert--warn" role="status">
                    <span className="alert__icon"><Icon name="help" /></span>
                    插件目录：{catalogWarning}
                  </p>
                )}
                {catalog.problems.map((problem) => (
                  <p className="alert alert--warn" role="status" key={problem}>
                    <span className="alert__icon"><Icon name="help" /></span>
                    跳过 {problem}
                  </p>
                ))}
              </div>
            )}

            <div
              className={`view is-enter${viewEmpty ? ' is-empty' : ''}`}
              key={tab}
              id="ps-view"
              role="tabpanel"
              aria-label="插件列表"
              aria-live="polite"
            >
              {loading ? (
                <div className="loading">正在读取插件…</div>
              ) : tab === 'installed' ? (
                installed.length > 0 ? (
                  installed.map(renderInstalledCard)
                ) : (
                  <div className="empty">
                    <div className="empty__art" aria-hidden="true" />
                    <h2>还没有安装插件</h2>
                    <p>从官方商店安装，或在下方从本地 zip 安装。</p>
                    <button className="btn btn--primary" type="button" onClick={() => switchTab('store')}>
                      <Icon name="store" />
                      去插件商店
                    </button>
                  </div>
                )
              ) : catalog.entries.length > 0 ? (
                catalog.entries.map(renderStoreCard)
              ) : (
                <div className="empty">
                  <div className="empty__icon" aria-hidden="true"><Icon name="store" /></div>
                  <h2>没有可安装的插件</h2>
                  <p>
                    {catalog.error
                      ? '官方目录不可用；仍可在下方从本地 zip 安装。'
                      : '把插件 zip 与同名 .sig 放进官方目录后刷新。'}
                  </p>
                </div>
              )}
            </div>

            {showFacts && (
              <div className="facts">
                <div className="fact">
                  <span className="fact__icon" aria-hidden="true"><Icon name="database" /></span>
                  <span>卸载保留数据</span>
                </div>
                <div className="fact">
                  <span className="fact__icon" aria-hidden="true"><Icon name="window" /></span>
                  <span>独立窗口运行</span>
                </div>
                <div className="fact">
                  <span className="fact__icon" aria-hidden="true"><Icon name="history" /></span>
                  <span>可回滚上一版</span>
                </div>
              </div>
            )}
          </div>

          <section className="dock" aria-labelledby="ps-dock-title">
            <div className="dock__icon" aria-hidden="true"><Icon name="package" /></div>
            <div className="dock__copy">
              <h2 id="ps-dock-title">从本地 zip 安装</h2>
              <p>自己构建或信任的第三方插件</p>
            </div>
            <form
              className="dock__form"
              onSubmit={(event) => { event.preventDefault(); void installLocal() }}
            >
              <input
                value={zipPath}
                onChange={(event) => setZipPath(event.target.value)}
                placeholder="C:\path\to\plugin.zip"
                aria-label="本地插件 zip 路径"
                spellCheck={false}
                autoComplete="off"
              />
              <button
                className={`btn btn--light${busy === 'install:local' ? ' is-busy' : ''}`}
                type="submit"
                disabled={!zipPath.trim() || !!busy}
              >
                <Icon name="download" />
                {busy === 'install:local' ? '安装中…' : '安装'}
              </button>
            </form>
            <button className="dock__help" type="button" aria-label="本地安装说明" aria-describedby="ps-dock-pop">
              <Icon name="help" />
            </button>
            <div className="dock__pop" id="ps-dock-pop" role="tooltip">
              <strong>本地包只在本机校验</strong>
              <p>不会进入官方商店，也不会自动更新。</p>
              <p>含本机程序的插件会以<b>当前用户权限</b>运行，只安装你信任的来源。</p>
            </div>
          </section>

          <footer className="footer">
            <span><Icon name="lock" />数据留在本机</span>
            <span><Icon name="shield" />官方包经签名校验后才可安装</span>
          </footer>
        </div>
      </div>

      <div className={`toast${toast ? ' is-on' : ''}`} role="status" aria-live="polite">
        <span className={`toast__ico${toast?.kind === 'info' ? ' toast__ico--info' : ''}`} aria-hidden="true">
          <Icon name={toast?.kind === 'info' ? 'help' : 'check'} />
        </span>
        <span>{toast?.message ?? ''}</span>
      </div>
    </div>
  )
}
