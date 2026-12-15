import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { bridge, petDrag, setPetSurface, type PetDragOrigin, type PetSurface } from '@/shell/ipc'
import { pluginApi, type PluginInfo } from '@/shell/pluginApi'
import type { AppConfig } from '@/shell/config'
import { RightClickMenu, type MenuIcon, type MenuItem } from '@/shell/RightClickMenu'
import { PanelHost } from '@/panel/PanelHost'
import { buildRegistry } from '@/shell/pluginRegistry'
import { plugins } from '@/plugins'
import { isDrag, type Point } from './gesture'
import { pickThemedQuip } from './quips'
import { menuBox, popupBox, settingsBox } from './popupLayout'
import { PetSettings } from './PetSettings'
import { PluginIcon, SettingsIcon, StoreIcon } from './PetIcons'
import { fitScale, readDisplayedViewport, type PetViewport } from './viewport'
import { MOODS, MOOD_HOLD_MS, SLEEP_AFTER_MS, moodForTheme, type Mood } from './mood'

/** 插件窗口打开失败时的提示：WebView2 被后台更新时给出可行动的文案。 */
function openFailureMessage(error: unknown, fallback: string): string {
  const text = error instanceof Error ? error.message : String(error)
  return text.includes('webview_runtime_updated')
    ? 'WebView2 已更新，请退出桌宠后重新打开。'
    : fallback
}

const enabledPlugins = buildRegistry(plugins)

/** 宿主自带图标的菜单行：SVG 跟随文字颜色，悬停变蓝。 */
function svgIcon(node: ReactNode): MenuIcon {
  return { kind: 'svg', node }
}

/** 插件自带图标：包内 png/svg，由宿主读成 data URL 下发。图片原样显示，不染色。 */
function pluginIcon(plugin: PluginInfo, fallback: ReactNode): MenuIcon {
  if (plugin.menuIcon) return { kind: 'image', src: plugin.menuIcon, alt: '' }
  return svgIcon(fallback)
}

const visibleMenuPlugins = (plugins: PluginInfo[]) =>
  plugins.filter((plugin) => plugin.compatible !== false && plugin.menuHidden !== true && plugin.windowIds.length > 0)

interface Props { config: AppConfig; onConfigChange: (next: AppConfig) => void }

export function PetView({ config, onConfigChange }: Props) {
  const [quip, setQuip] = useState('')
  const [surface, setSurface] = useState<PetSurface>({ mode: 'pet', width: 128, height: 128, petX: 0, petY: 0 })
  const [pluginId, setPluginId] = useState<string | null>(null)
  const [menuOpenedWithKeyboard, setMenuOpenedWithKeyboard] = useState(false)
  const [locked, setLocked] = useState(config.lockPosition)
  const [showQuips, setShowQuips] = useState(config.showQuips)
  const [installedPlugins, setInstalledPlugins] = useState<PluginInfo[]>([])
  const refreshPlugins = useCallback(async () => {
    try {
      const next = await pluginApi.list()
      setInstalledPlugins(next)
      return next
    } catch {
      /* Menu falls back to built-in entries when the registry is unavailable. */
      return null
    }
  }, [])
  useEffect(() => { void refreshPlugins() }, [refreshPlugins])
  const start = useRef<Point | null>(null)
  const dragging = useRef(false)
  // 拖动期间：原生窗口起点、最新目标坐标、是否有一次移动在途。保证 IPC 按序、不堆积。
  const origin = useRef<Promise<PetDragOrigin | null> | null>(null)
  const pending = useRef<Point | null>(null)
  const inFlight = useRef<Promise<void> | null>(null)
  const changing = useRef(false)
  const hideTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const petButton = useRef<HTMLDivElement>(null)

  const [mood, setMood] = useState<Mood>('idle')
  const moodTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const sleepTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const lastQuip = useRef('')

  useEffect(() => () => {
    for (const timer of [hideTimer, moodTimer, sleepTimer]) if (timer.current) clearTimeout(timer.current)
  }, [])
  // 换表情：犯困要一直保持到用户交互叫醒；其它非待机表情只保持一会儿，和气泡一起回到待机。
  const showMood = useCallback((next: Mood) => {
    setMood(next)
    if (moodTimer.current) clearTimeout(moodTimer.current)
    moodTimer.current = next === 'idle' || next === 'sleepy' ? null : setTimeout(() => setMood('idle'), MOOD_HOLD_MS)
  }, [])
  const say = useCallback((text?: string) => {
    if (!showQuips && !text) return
    let next = text
    // 自己说的话按台词主题换表情；报错提示不换。
    if (!next) {
      const picked = pickThemedQuip('all', lastQuip.current)
      next = picked.text
      showMood(moodForTheme(picked.theme))
    }
    lastQuip.current = next
    setQuip(next)
    if (hideTimer.current) clearTimeout(hideTimer.current)
    hideTimer.current = setTimeout(() => setQuip(''), 3200)
  }, [showQuips, showMood])

  // 窗口尺寸切换是异步的。切换进行中又来新请求（比如刚收起就马上右键）时不丢弃，
  // 记下最新一次，等当前切换完成后再执行，避免“点了没反应”。
  const queued = useRef<{ mode: PetSurface['mode']; id?: string; rows: number } | null>(null)
  // 最近一次“要去”的状态。快速连续右键时按它来切换，而不是按还没刷新的界面状态。
  const target = useRef<PetSurface['mode']>('pet')
  const shown = useRef<PetSurface['mode']>('pet')
  // 插件贡献的行数决定浮层高度。记下最近一次撑窗口用的行数，收起时不传（用不到）。
  const changeSurface = async (mode: PetSurface['mode'], id?: string, rows = 0) => {
    target.current = mode
    if (changing.current) { queued.current = { mode, id, rows }; return }
    changing.current = true
    try {
      const next = await setPetSurface(mode, rows)
      shown.current = mode
      setSurface(next)
      setPluginId(mode === 'panel' ? id ?? null : null)
      setQuip('')
      if (mode === 'pet') petButton.current?.focus()
    } catch {
      if (!queued.current) target.current = shown.current
      say('暂时无法展开，请稍后再试。')
    }
    finally {
      changing.current = false
      const nextRequest = queued.current
      queued.current = null
      // 同 mode 的请求也可能带有新的行数（例如菜单显隐变化），不能按 mode
      // 相同就丢弃；始终执行最新排队的这一次。
      if (nextRequest) void changeSurface(nextRequest.mode, nextRequest.id, nextRequest.rows)
    }
  }
  const openPanel = async (id: string) => {
    if (!enabledPlugins.some((p) => p.id === id)) throw new Error('功能不存在或已禁用')
    await changeSurface('panel', id)
  }
  const closePanel = async () => { await changeSurface('pet') }

  // 只保留最新目标坐标，一次只发一个移动请求，避免快速拖动时 IPC 乱序或堆积。
  const flushDrag = (): Promise<void> => {
    if (inFlight.current) return inFlight.current
    const run = (async () => {
      try {
        const base = await origin.current
        while (base && pending.current) {
          const delta = pending.current
          pending.current = null
          await petDrag.move({
            x: Math.round(base.x + delta.x * base.scaleFactor),
            y: Math.round(base.y + delta.y * base.scaleFactor),
          })
        }
      } catch { /* 单次移动失败不打断拖动，下一次移动会重试 */ }
      finally { inFlight.current = null }
    })()
    inFlight.current = run
    return run
  }
  const finishDrag = async () => {
    await flushDrag()
    if (pending.current) await flushDrag()
    const base = await origin.current
    dragging.current = false
    origin.current = null
    pending.current = null
    if (!base) { say('拖动失败，请重试。'); return }
    try { await petDrag.end() } catch { say('位置没保存上，下次启动可能回到原处。') }
  }

  // 设置只改本地配置；保存失败时界面状态不变。
  const saveConfig = async (patch: Partial<AppConfig>) => {
    const next = { ...config, lockPosition: locked, showQuips, ...patch }
    try {
      await bridge.setAppConfig(next)
      setLocked(next.lockPosition)
      setShowQuips(next.showQuips)
      onConfigChange(next)
    } catch { say('设置没保存上，请重试。') }
  }
  // 插件贡献到设置浮层的行：点击收起浮层，打开该插件清单里指向的窗口。
  const openSettingsEntry = async (pluginId: string, windowId: string) => {
    try {
      await changeSurface('pet')
      await pluginApi.open(pluginId, windowId, 'settings')
    } catch (error) {
      say(openFailureMessage(error, '暂时无法打开，请重试。'))
    }
  }
  const settingsRows = [...installedPlugins]
    .filter((plugin) => plugin.compatible !== false)
    .sort((a, b) => a.menuOrder - b.menuOrder || a.name.localeCompare(b.name))
    .flatMap((plugin) => plugin.settingsEntries.map((entry) => ({ plugin, entry })))
    .sort((a, b) => a.entry.order - b.entry.order || a.plugin.menuOrder - b.plugin.menuOrder || a.plugin.name.localeCompare(b.plugin.name))
    .map(({ plugin, entry }) => ({
      id: entry.id,
      label: entry.label,
      icon: entry.icon,
      order: entry.order,
      open: () => { void openSettingsEntry(plugin.id, entry.window) },
    }))
  const openManifestPlugin = async (plugin: PluginInfo) => {
    const windowId = plugin.menuWindow ?? plugin.defaultWindow ?? plugin.windowIds[0]
    if (!windowId) {
      say('这个插件没有可打开的窗口。')
      return
    }
    try {
      await changeSurface('pet')
      await pluginApi.open(plugin.id, windowId, 'menu')
    } catch (error) {
      say(openFailureMessage(error, '暂时无法打开插件，请重试。'))
    }
  }
  const openPluginStore = async () => {
    try {
      await changeSurface('pet')
      await pluginApi.openStore()
    } catch {
      say('暂时无法打开插件窗口，请重试。')
    }
  }
  const pluginItems: MenuItem[] = visibleMenuPlugins(installedPlugins)
    .sort((a, b) => a.menuOrder - b.menuOrder || a.name.localeCompare(b.name))
    .map((plugin) => ({
      id: `manifest-${plugin.id}`,
      label: plugin.menuLabel || plugin.name,
      icon: pluginIcon(plugin, <PluginIcon className="ctx-menu__icon" />),
      onSelect: () => { void openManifestPlugin(plugin) },
    }))
  const items: MenuItem[] = [
    ...pluginItems,
    {
      id: 'plugin-store', label: '插件商店', icon: svgIcon(<StoreIcon className="ctx-menu__icon" />),
      onSelect: () => { void openPluginStore() },
    },
    {
      id: 'settings', label: '设置', icon: svgIcon(<SettingsIcon className="ctx-menu__icon" />),
      onSelect: () => { void openSettings() },
    },
  ]
  // 浮层基线尺寸已经含 1 个插件（待办）和它的 1 条设置行；只有超出基线的行才把窗口撑高。
  // 这样只装待办时窗口尺寸与以前完全一致，多装插件才变高。
  const BASE_ROWS = 1
  // 右键小灯笼鱼：收起时打开菜单，展开任何内容时收起。
  // “开还是关”必须在任何 await 之前判定并记下：拉插件列表期间若再来一次右键，
  // 要按“已打开”处理去收起，而不是又开一次。
  const toggleMenu = (openedWithKeyboard: boolean) => {
    const opening = target.current === 'pet'
    if (!opening) { void changeSurface('pet'); return }
    setMenuOpenedWithKeyboard(openedWithKeyboard)
    target.current = 'menu'
    void (async () => {
      // 先拿到最新插件列表再撑窗口：否则装了新插件后第一次打开会矮一行。
      const next = await refreshPlugins()
      // 拉列表期间用户已经改了主意（又右键、按 Esc、点了收起）：不再把菜单弹回来。
      if (target.current !== 'menu') return
      const count = next ? visibleMenuPlugins(next).length : pluginItems.length
      await changeSurface('menu', undefined, Math.max(0, count - BASE_ROWS))
    })()
  }
  const openSettings = async () => {
    target.current = 'settings'
    const next = await refreshPlugins()
    if (target.current !== 'settings') return
    const count = next ? next.reduce((sum, plugin) => sum + plugin.settingsEntries.length, 0) : settingsRows.length
    await changeSurface('settings', undefined, Math.max(0, count - BASE_ROWS))
  }

  // 插件可在运行时显示/隐藏自己的菜单项。收到通知后重新拉取最新状态；
  // 菜单正开着时还要按新的行数重新撑高原生 surface。
  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | undefined
    void pluginApi.onMenuChanged(() => {
      void (async () => {
        const next = await refreshPlugins()
        if (disposed || target.current !== 'menu' || !next) return
        const count = visibleMenuPlugins(next).length
        await changeSurface('menu', undefined, Math.max(0, count - BASE_ROWS))
      })()
    }).then((stop) => {
      if (disposed) stop()
      else unlisten = stop
    }).catch(() => { /* 非原生预览没有事件通道。 */ })
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [refreshPlugins])

  // 原生层返回的是逻辑尺寸，但 WebView2 的缩放和 Windows 系统缩放可能不同步（实测 128 逻辑像素的窗口
  // 里视口只有 91px）。按“实际看到的视口”等比缩放整个内容层，保证小灯笼鱼和浮层都能完整落在窗口内。
  // innerWidth 是布局视口，页面缩放/系统文字缩放后它会和 visualViewport 不一致；用小的那个。
  // 最小化、锁屏或显示器休眠时视口会短暂变成 0×0；这种值必须忽略，否则缩放会掉回 1。
  const initialViewport = (): PetViewport | null => {
    const visual = window.visualViewport
    return readDisplayedViewport(
      window.innerWidth,
      window.innerHeight,
      visual ? { width: visual.width, height: visual.height } : null,
    )
  }
  const [viewport, setViewport] = useState<PetViewport | null>(initialViewport)
  useEffect(() => {
    const measure = () => {
      const visual = window.visualViewport
      const next = readDisplayedViewport(
        window.innerWidth,
        window.innerHeight,
        visual ? { width: visual.width, height: visual.height } : null,
      )
      if (!next) return
      setViewport((previous) => (previous && previous.w === next.w && previous.h === next.h ? previous : next))
    }
    // 触控板捏合或 Ctrl+滚轮会改 WebView2 的页面缩放：窗口没变，内容却被放大裁切。
    // page zoom 不在页面里生效，光 preventDefault 拦不住，发现 scale 变了就把原生缩放归位。
    const resetZoom = () => {
      const visual = window.visualViewport
      if (!visual || Math.abs(visual.scale - 1) <= 0.01) return
      void import('@tauri-apps/api/webview')
        .then(({ getCurrentWebview }) => getCurrentWebview().setZoom(1))
        .catch(() => {})
    }
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) e.preventDefault()
      resetZoom()
    }
    const onTouch = () => resetZoom()
    const blockZoomKeys = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && ['+', '-', '=', '0'].includes(e.key)) e.preventDefault()
    }
    measure()
    window.addEventListener('resize', measure)
    window.addEventListener('focus', measure)
    document.addEventListener('visibilitychange', measure)
    const visual = window.visualViewport
    visual?.addEventListener('resize', measure)
    visual?.addEventListener('resize', resetZoom)
    visual?.addEventListener('scroll', measure)
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure)
    observer?.observe(document.documentElement)
    window.addEventListener('wheel', onWheel, { passive: false })
    window.addEventListener('touchmove', onTouch, { passive: true })
    window.addEventListener('keydown', blockZoomKeys)
    return () => {
      window.removeEventListener('resize', measure)
      window.removeEventListener('focus', measure)
      document.removeEventListener('visibilitychange', measure)
      visual?.removeEventListener('resize', measure)
      visual?.removeEventListener('resize', resetZoom)
      visual?.removeEventListener('scroll', measure)
      observer?.disconnect()
      window.removeEventListener('wheel', onWheel)
      window.removeEventListener('touchmove', onTouch)
      window.removeEventListener('keydown', blockZoomKeys)
    }
  }, [])
  // 桌宠窗口里不需要浏览器自带的“检查/打印/另存为”菜单；输入框里仍保留系统菜单，方便粘贴。
  useEffect(() => {
    const block = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null
      if (target?.closest('input, textarea, [contenteditable="true"]')) return
      event.preventDefault()
    }
    document.addEventListener('contextmenu', block)
    return () => document.removeEventListener('contextmenu', block)
  }, [])
  // 闲置久了犯困、灯变暗。任何交互都叫醒它并重新计时；展开菜单或浮层时不犯困。
  const wake = useCallback(() => {
    if (sleepTimer.current) clearTimeout(sleepTimer.current)
    setMood((current) => (current === 'sleepy' ? 'idle' : current))
    const doze = () => {
      if (shown.current !== 'pet') { sleepTimer.current = setTimeout(doze, SLEEP_AFTER_MS); return }
      sleepTimer.current = null
      showMood('sleepy')
    }
    sleepTimer.current = setTimeout(doze, SLEEP_AFTER_MS)
  }, [showMood])
  useEffect(() => { wake() }, [wake])
  const look = MOODS[mood]

  const fit = fitScale(viewport, surface.width, surface.height)

  return (
    <div className={`pet-root pet-root--${surface.mode}`} style={{ width: surface.width, height: surface.height, transform: fit < 1 ? `scale(${fit})` : undefined, transformOrigin: '0 0' }}
      onKeyDown={(e) => {
      if (e.key === 'Escape') { e.stopPropagation(); void closePanel() }
    }}>
      {surface.mode === 'panel' && pluginId && <div className="pet-popup" style={popupBox(surface)}>
        <PanelHost pluginId={pluginId} onOpen={openPanel} onClose={closePanel} />
      </div>}
      {surface.mode === 'settings' && <div className="pet-popup" style={settingsBox(surface, settingsRows.length)}>
        <PetSettings locked={locked} showQuips={showQuips} pluginRows={settingsRows}
          onToggleLock={() => { void saveConfig({ lockPosition: !locked }) }}
          onToggleQuips={() => { void saveConfig({ showQuips: !showQuips }) }}
          onQuit={() => { void bridge.quitApp() }}
          onClose={() => { void closePanel() }} />
      </div>}
      {surface.mode === 'menu' && (() => {
        const box = menuBox(surface, items.length)
        return <RightClickMenu x={box.left} y={box.top} items={items} openedWithKeyboard={menuOpenedWithKeyboard} onDismiss={() => { void closePanel() }} />
      })()}
      <div className="pet-dock" style={{ left: surface.petX, top: surface.petY }}>
        {quip && <div className="pet-bubble" role="status">{quip}</div>}
        <div ref={petButton} className={`pet-body${mood === 'sleepy' ? ' pet-body--sleepy' : ''}`} data-mood={mood} role="button" tabIndex={0} aria-label="桌宠，右键打开或收起菜单" aria-expanded={surface.mode !== 'pet'}
          onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); wake(); if (!dragging.current) { start.current = null; toggleMenu(false) } }}
          onKeyDown={(e) => {
            wake()
            if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); toggleMenu(true) }
            else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); say() }
          }}
          onPointerDown={(e) => {
            if (e.button !== 0) return
            wake()
            // 捕获指针：鼠标移出小灯笼鱼区域时仍能收到移动事件。菜单或待办展开时也可以拖。
            e.currentTarget.setPointerCapture(e.pointerId)
            start.current = { x: e.screenX, y: e.screenY }
            dragging.current = false
            origin.current = null
          }}
          onPointerMove={(e) => {
            const from = start.current
            if (!from || locked) return
            if (!dragging.current) {
              if (!isDrag(from, { x: e.screenX, y: e.screenY })) return
              dragging.current = true
              origin.current = petDrag.begin().catch(() => null)
            }
            pending.current = { x: e.screenX - from.x, y: e.screenY - from.y }
            void flushDrag()
          }}
          onPointerUp={(e) => {
            if (e.button !== 0 || !start.current) return
            if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId)
            start.current = null
            if (dragging.current) void finishDrag()
            else say()
          }}
          onPointerCancel={(e) => {
            if (!start.current) return
            if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId)
            start.current = null
            if (dragging.current) void finishDrag()
          }}>
          <div className="pet-art" data-mood={mood}>
            <span className="pet-lure" aria-hidden="true" style={{ left: `${look.lureX}%`, top: `${look.lureY}%`, opacity: look.glow }} />
            <img className="pet-sprite" src={look.src} alt="小灯笼鱼" draggable={false} />
          </div>
        </div>
      </div>
    </div>
  )
}
