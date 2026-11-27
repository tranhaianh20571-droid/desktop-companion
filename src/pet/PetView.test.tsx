// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { PetView } from './PetView'
import { DEFAULT_CONFIG } from '@/shell/config'
import { bridge, modelApi, petDrag, setPetSurface } from '@/shell/ipc'
import { pluginApi } from '@/shell/pluginApi'

const layout = (mode: string) => {
  const size: Record<string, [number, number]> = { pet: [128, 128], menu: [224, 424], settings: [344, 542], panel: [420, 620] }
  const [width, height] = size[mode]
  return { mode, width, height, petX: width - 128, petY: height - 128 }
}
vi.mock('@/shell/ipc', () => ({
  setPetSurface: vi.fn(async (mode: string) => layout(mode)),
  bridge: { openCoachWindow: vi.fn(async () => undefined), openSettingsWindow: vi.fn(async () => undefined), openPanel: vi.fn(), closePanel: vi.fn(), quitApp: vi.fn(), setAppConfig: vi.fn(async () => undefined) },
  modelApi: { get: vi.fn(async () => ({ endpoint: 'https://api.example.com', model: 'qwen3-max', temperature: 0.3, timeoutSecs: 30, useSystemProxy: false, previewBeforeSend: true, hasKey: true, configured: true, endpointHost: 'api.example.com' })), save: vi.fn(), test: vi.fn() },
  petDrag: {
    begin: vi.fn(async () => ({ x: 1000, y: 500, scaleFactor: 1.5 })),
    move: vi.fn(async () => undefined),
    end: vi.fn(async () => undefined),
  },
}))
const TODO_ICON = 'data:image/png;base64,dG9kbw=='
const todoPlugin = {
  id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0', source: 'official', integrity: 'ok',
  installedAt: 0, entryUi: 'ui/index.html', windowIds: ['popup', 'management'],
  hasSidecar: true, menuLabel: '待办', menuOrder: 10, menuIcon: TODO_ICON, defaultWindow: 'popup', compatible: true,
  settingsEntries: [{ id: 'com.desktopcompanion.todo#management', label: '待办管理', icon: TODO_ICON, window: 'management', order: 100 }],
}
vi.mock('@/shell/pluginApi', () => ({
  pluginApi: {
    list: vi.fn(async () => [structuredClone(todoPlugin)]),
    open: vi.fn(async () => 'plugin-popup'),
    openStore: vi.fn(async () => undefined),
    installLocal: vi.fn(),
    uninstall: vi.fn(),
    catalog: vi.fn(async () => []),
    installOfficial: vi.fn(),
  },
}))
vi.mock('@/panel/PanelHost', () => ({ PanelHost: ({ onClose }: { onClose: () => void }) => <section aria-label="同窗待办"><button onClick={onClose}>收起待办</button></section> }))
vi.mock('@/plugins', () => ({ plugins: [
  { id: 'noticehub', name: '待办', icon: 'x', menuOrder: 1, Panel: () => null },
  { id: 'example', name: '示例插件', icon: 'x', menuOrder: 100, Panel: () => null, enabled: false },
] }))

beforeAll(() => {
  // jsdom 没有 pointer capture，补上空实现。
  HTMLElement.prototype.setPointerCapture = vi.fn()
  HTMLElement.prototype.hasPointerCapture = vi.fn(() => true)
  HTMLElement.prototype.releasePointerCapture = vi.fn()
})
afterEach(() => { cleanup(); vi.clearAllMocks() })

const whale = () => screen.getByRole('button', { name: /桌宠，右键/ })
const drag = async (dx: number) => {
  fireEvent.pointerDown(whale(), { button: 0, pointerId: 1, screenX: 100, screenY: 100 })
  fireEvent.pointerMove(whale(), { pointerId: 1, screenX: 100 + dx, screenY: 100 })
  fireEvent.pointerUp(whale(), { button: 0, pointerId: 1, screenX: 100 + dx, screenY: 100 })
}

describe('右键开关菜单', () => {
  it('右键打开，再右键收起', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    expect(await screen.findByRole('menu')).toBeTruthy()
    expect(setPetSurface).toHaveBeenLastCalledWith('menu', 0)
    fireEvent.contextMenu(whale())
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull())
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
  })

  it('鼠标打开时不聚焦任何菜单项，按方向键后才选中第一项', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    const menu = await screen.findByRole('menu')
    expect(document.activeElement).toBe(menu)
    const todo = await screen.findByRole('menuitem', { name: '待办' })
    fireEvent.keyDown(menu, { key: 'ArrowDown' })
    expect(document.activeElement).toBe(todo)
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' })
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull())
    expect(document.activeElement).toBe(whale())
  })

  it('用键盘打开时聚焦第一项，方向键可以循环', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    whale().focus()
    fireEvent.keyDown(whale(), { key: 'F10', shiftKey: true })
    const first = await screen.findByRole('menuitem', { name: '待办' })
    expect(document.activeElement).toBe(first)
    fireEvent.keyDown(first, { key: 'ArrowUp' })
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: '设置' }))
  })

  it('菜单提供已安装插件、复盘、插件商店和设置四个入口', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    await screen.findByRole('menu')
    await screen.findByRole('menuitem', { name: '待办' })
    expect(screen.getAllByRole('menuitem').map((b) => b.textContent))
      .toEqual(['待办', 'AI 协作复盘', '插件商店', '设置'])
  })

  it('菜单里已安装插件用插件自带的图标，不是宿主默认图标', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    const todo = await screen.findByRole('menuitem', { name: '待办' })
    expect(todo.querySelector('img')?.getAttribute('src')).toBe(TODO_ICON)
    // 宿主自带入口仍是线性 SVG，不带图片
    expect(screen.getByRole('menuitem', { name: '设置' }).querySelector('img')).toBeNull()
  })

  it('插件没提供图标时菜单用宿主默认图标', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{ ...structuredClone(todoPlugin), menuIcon: null }])
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    const todo = await screen.findByRole('menuitem', { name: '待办' })
    expect(todo.querySelector('img')).toBeNull()
    expect(todo.querySelector('svg.pet-icon')).not.toBeNull()
  })

  it('多装插件时把超出的行数交给宿主撑高菜单', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([
      structuredClone(todoPlugin),
      { ...structuredClone(todoPlugin), id: 'com.example.notes', name: '笔记', menuLabel: '笔记', menuOrder: 20, menuIcon: null, settingsEntries: [] },
    ])
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    await screen.findByRole('menu')
    expect(await screen.findByRole('menuitem', { name: '笔记' })).toBeTruthy()
    expect(setPetSurface).toHaveBeenLastCalledWith('menu', 1)
  })

  it('打开独立复盘窗口时收起菜单', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: 'AI 协作复盘' }))
    await waitFor(() => expect(bridge.openCoachWindow).toHaveBeenCalledOnce())
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
    expect(screen.queryByRole('menu')).toBeNull()
    expect(screen.queryByRole('region', { name: '同窗待办' })).toBeNull()
  })

  it('插件商店入口打开插件窗口并收起菜单', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '插件商店' }))
    await waitFor(() => expect(pluginApi.openStore).toHaveBeenCalledOnce())
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('左键点小鲸鱼不收起菜单（说话照常）', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    await screen.findByRole('menu')
    fireEvent.pointerDown(whale(), { button: 0, pointerId: 1, screenX: 100, screenY: 100 })
    fireEvent.pointerUp(whale(), { button: 0, pointerId: 1, screenX: 100, screenY: 100 })
    expect(screen.getByRole('menu')).toBeTruthy()
    expect(screen.getByRole('status')).toBeTruthy()
  })

  it('点击已安装插件后收起菜单并打开插件窗口', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '待办' }))
    await waitFor(() => expect(pluginApi.open).toHaveBeenCalledWith('com.desktopcompanion.todo', 'popup'))
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('WebView2 在后台更新后给出重启提示', async () => {
    vi.mocked(pluginApi.open).mockRejectedValueOnce(new Error('webview_runtime_updated'))
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '待办' }))
    await waitFor(() =>
      expect(screen.getByRole('status').textContent).toContain('WebView2 已更新，请退出桌宠后重新打开。'),
    )
  })
})

describe('拖动', () => {
  it('菜单开着也能拖，拖完菜单还在', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    await screen.findByRole('menu')
    await drag(20)
    await waitFor(() => expect(petDrag.end).toHaveBeenCalledOnce())
    expect(petDrag.move).toHaveBeenLastCalledWith({ x: 1030, y: 500 })
    expect(screen.getByRole('menu')).toBeTruthy()
  })

  it('收起状态按 DPI 换算移动窗口，松手保存位置且不说话', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.pointerDown(whale(), { button: 0, pointerId: 1, screenX: 100, screenY: 100 })
    fireEvent.pointerMove(whale(), { pointerId: 1, screenX: 120, screenY: 110 })
    fireEvent.pointerUp(whale(), { button: 0, pointerId: 1, screenX: 120, screenY: 110 })
    await waitFor(() => expect(petDrag.end).toHaveBeenCalledOnce())
    expect(petDrag.move).toHaveBeenLastCalledWith({ x: 1030, y: 515 })
    expect(screen.queryByRole('status')).toBeNull()
  })

  it('没超过阈值算点击，不调用拖动接口', () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.pointerDown(whale(), { button: 0, pointerId: 1, screenX: 100, screenY: 100 })
    fireEvent.pointerMove(whale(), { pointerId: 1, screenX: 103, screenY: 101 })
    fireEvent.pointerUp(whale(), { button: 0, pointerId: 1, screenX: 103, screenY: 101 })
    expect(petDrag.begin).not.toHaveBeenCalled()
    expect(screen.getByRole('status')).toBeTruthy()
  })

  it('旧配置里开着鼠标穿透不影响拖动；锁定位置时拖不动', async () => {
    const { unmount } = render(<PetView config={{ ...DEFAULT_CONFIG, clickThrough: true }} onConfigChange={() => {}} />)
    await drag(40)
    await waitFor(() => expect(petDrag.end).toHaveBeenCalledOnce())
    unmount(); vi.clearAllMocks()
    render(<PetView config={{ ...DEFAULT_CONFIG, lockPosition: true }} onConfigChange={() => {}} />)
    await drag(40)
    expect(petDrag.begin).not.toHaveBeenCalled()
  })
})

describe('设置', () => {
  it('锁定位置、点击说话、退出都在设置里，开关会保存', async () => {
    const onConfigChange = vi.fn()
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={onConfigChange} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '设置' }))
    const lock = await screen.findByRole('switch', { name: /锁定位置/ })
    expect((lock as HTMLInputElement).checked).toBe(false)
    fireEvent.click(lock)
    await waitFor(() => expect(bridge.setAppConfig).toHaveBeenCalledWith(expect.objectContaining({ lockPosition: true })))
    expect((screen.getByRole('switch', { name: /锁定位置/ }) as HTMLInputElement).checked).toBe(true)
    fireEvent.click(screen.getByRole('switch', { name: /点击说话/ }))
    await waitFor(() => expect(bridge.setAppConfig).toHaveBeenLastCalledWith(expect.objectContaining({ lockPosition: true, showQuips: false })))
    fireEvent.click(screen.getByRole('button', { name: '退出桌宠' }))
    expect(bridge.quitApp).toHaveBeenCalledOnce()
    expect(modelApi.get).not.toHaveBeenCalled()
  })

  it('模型设置在独立窗口打开，并收起设置浮层', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '设置' }))
    fireEvent.click(await screen.findByRole('button', { name: /模型设置/ }))
    await waitFor(() => expect(bridge.openSettingsWindow).toHaveBeenCalledOnce())
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
  })

  it('待办管理是插件清单声明的设置行，点击打开该插件的 management 窗口', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '设置' }))
    const row = await screen.findByRole('button', { name: '待办管理' })
    expect(row.querySelector('img')?.getAttribute('src')).toBe(TODO_ICON)
    fireEvent.click(row)
    await waitFor(() => expect(pluginApi.open).toHaveBeenLastCalledWith('com.desktopcompanion.todo', 'management'))
    expect(setPetSurface).toHaveBeenLastCalledWith('pet', 0)
  })

  it('只装一个插件时设置浮层不额外加高；插件行超出基线才把行数交给宿主', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '设置' }))
    await screen.findByRole('button', { name: '待办管理' })
    expect(setPetSurface).toHaveBeenLastCalledWith('settings', 0)
    cleanup(); vi.clearAllMocks()
    vi.mocked(pluginApi.list).mockResolvedValue([{
      ...structuredClone(todoPlugin),
      settingsEntries: [
        ...structuredClone(todoPlugin.settingsEntries),
        { id: 'com.desktopcompanion.todo#popup', label: '待办弹层', icon: null, window: 'popup', order: 20 },
      ],
    }])
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    fireEvent.click(await screen.findByRole('menuitem', { name: '设置' }))
    await screen.findByRole('button', { name: '待办弹层' })
    expect(setPetSurface).toHaveBeenLastCalledWith('settings', 1)
    fireEvent.click(screen.getByRole('button', { name: '待办弹层' }))
    await waitFor(() => expect(pluginApi.open).toHaveBeenLastCalledWith('com.desktopcompanion.todo', 'popup'))
  })
})

describe('切换进行中的新请求不丢失', () => {
  it('收起还没完成时又右键，收起完成后菜单照样打开', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    fireEvent.contextMenu(whale())
    await screen.findByRole('menu')
    let release!: () => void
    vi.mocked(setPetSurface).mockImplementationOnce(() => new Promise((resolve) => {
      release = () => resolve(layout('pet') as never)
    }))
    fireEvent.contextMenu(whale())   // 收起：挂起中
    fireEvent.contextMenu(whale())   // 收起还没完成时又右键：想再打开
    await waitFor(() => expect(setPetSurface).toHaveBeenCalledTimes(2))
    release()
    expect(await screen.findByRole('menu')).toBeTruthy()
    expect(setPetSurface).toHaveBeenLastCalledWith('menu', 0)
  })
})

describe('打开菜单前要先拉插件列表', () => {
  // 让 pluginApi.list 挂起，模拟“拉列表还没回来”的窗口期。返回的函数用来放行并给出列表。
  const holdList = () => {
    let release!: (plugins: ReturnType<typeof structuredClone<typeof todoPlugin>>[]) => void
    vi.mocked(pluginApi.list).mockImplementationOnce(() => new Promise((resolve) => {
      release = resolve
    }))
    return () => release([structuredClone(todoPlugin)])
  }

  it('拉列表期间连点两次右键是“开→关”，不会开了又开', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    const release = holdList()
    fireEvent.contextMenu(whale())   // 想打开：卡在拉列表
    fireEvent.contextMenu(whale())   // 列表还没回来又右键：应当算“收起”
    release()
    await waitFor(() => expect(pluginApi.list).toHaveBeenCalled())
    // 给所有微任务跑完的机会
    await Promise.resolve()
    await new Promise((resolve) => setTimeout(resolve, 20))
    // 第二次右键已被判定为收起，所以菜单不该被撑开
    expect(setPetSurface).not.toHaveBeenCalledWith('menu', expect.anything())
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('拉列表期间按 Esc 收起后，菜单不会又弹回来', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    const release = holdList()
    fireEvent.contextMenu(whale())
    fireEvent.keyDown(whale(), { key: 'Escape' })
    release()
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(setPetSurface).not.toHaveBeenCalledWith('menu', expect.anything())
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('列表回来后菜单正常打开，并把超出的行数交给宿主', async () => {
    render(<PetView config={DEFAULT_CONFIG} onConfigChange={() => {}} />)
    const release = holdList()
    fireEvent.contextMenu(whale())
    expect(screen.queryByRole('menu')).toBeNull()   // 列表没回来前不渲染菜单
    release()
    expect(await screen.findByRole('menu')).toBeTruthy()
    expect(setPetSurface).toHaveBeenLastCalledWith('menu', 0)
  })
})
