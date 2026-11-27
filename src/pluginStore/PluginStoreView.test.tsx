// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PluginStoreView } from './PluginStoreView'
import { pluginApi } from '@/shell/pluginApi'

const todoEntry = {
  id: 'com.desktopcompanion.todo',
  name: '待办',
  version: '0.4.0',
  zipPath: 'C:\\plugins\\todo-0.4.0.zip',
  sha256: 'abcdef0123456789abcdef0123456789',
  sizeBytes: 3_800_000,
  verified: true,
  installable: true,
  action: 'install',
  reason: null,
  permissions: ['本机程序（sidecar）', '2 个窗口'],
  windowIds: ['popup', 'management'],
  hasSidecar: true,
  compatible: true,
  installedVersion: null,
}

vi.mock('@/shell/pluginApi', () => ({
  pluginApi: {
    list: vi.fn(async () => []),
    open: vi.fn(async () => 'plugin-popup'),
    installLocal: vi.fn(async () => ({ id: 'local.plugin', name: '本地插件' })),
    uninstall: vi.fn(async () => undefined),
    rollback: vi.fn(async () => ({ id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0' })),
    catalog: vi.fn(async () => ({ directory: 'C:\\app\\official', error: null, problems: [], entries: [todoEntry] })),
    installOfficial: vi.fn(async () => ({ id: 'com.desktopcompanion.todo', name: '待办' })),
    openStore: vi.fn(async () => undefined),
  },
}))

afterEach(() => { cleanup(); vi.clearAllMocks() })

describe('插件商店', () => {
  it('官方包安装需要先确认，再把 zip 路径交给宿主', async () => {
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    await screen.findByText('待办')
    expect(screen.getByText('签名已验证')).toBeTruthy()
    fireEvent.click(await screen.findByRole('button', { name: '安装' }))
    expect(pluginApi.installOfficial).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: '确认安装并读取包内清单' }))
    await waitFor(() => expect(pluginApi.installOfficial).toHaveBeenCalledWith('C:\\plugins\\todo-0.4.0.zip'))
  })

  it('未验证的包禁用安装并说明原因', async () => {
    vi.mocked(pluginApi.catalog).mockResolvedValueOnce({
      directory: 'C:\\app\\official',
      error: null,
      problems: [],
      entries: [{ ...todoEntry, verified: false, installable: false, reason: '缺少同名 .sig，未验证的包不能作为官方安装' }],
    })
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    const install = await screen.findByRole('button', { name: '签名未通过，不能安装' })
    expect((install as HTMLButtonElement).disabled).toBe(true)
    expect(screen.getByText('缺少同名 .sig，未验证的包不能作为官方安装')).toBeTruthy()
  })

  it('目录缺失只出警告，本地安装仍可用', async () => {
    vi.mocked(pluginApi.catalog).mockResolvedValueOnce({
      directory: null,
      error: '找不到官方插件目录，已尝试：C:\\app\\official',
      problems: [],
      entries: [],
    })
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    expect(await screen.findByText(/找不到官方插件目录/)).toBeTruthy()
    expect(screen.getByText('没有可安装的插件')).toBeTruthy()
    const input = screen.getByLabelText('本地插件 zip 路径')
    fireEvent.change(input, { target: { value: 'C:\\tmp\\plugin.zip' } })
    fireEvent.click(screen.getByRole('button', { name: '安装 zip' }))
    await waitFor(() => expect(pluginApi.installLocal).toHaveBeenCalledWith('C:\\tmp\\plugin.zip'))
  })

  it('已安装插件显示打开和卸载，卸载需要二次确认', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0', source: 'official', integrity: 'ok',
      installedAt: 0, entryUi: 'ui/index.html', windowIds: ['popup', 'management'],
      hasSidecar: true, menuLabel: '待办', menuOrder: 10, menuIcon: null, settingsEntries: [], defaultWindow: 'popup', compatible: true,
    }])
    render(<PluginStoreView />)
    await screen.findByText('官方收录')
    fireEvent.click(screen.getByRole('button', { name: '打开' }))
    await waitFor(() => expect(pluginApi.open).toHaveBeenCalledWith('com.desktopcompanion.todo', 'popup'))
    const remove = screen.getByRole('button', { name: '卸载' })
    fireEvent.click(remove)
    expect(pluginApi.uninstall).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: '再点一次确认卸载' }))
    await waitFor(() => expect(pluginApi.uninstall).toHaveBeenCalledWith('com.desktopcompanion.todo'))
  })

  it('文件被修改时显示重装提示，商店给出修复入口', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0', source: 'official', integrity: 'modified',
      installedAt: 0, entryUi: 'ui/index.html', windowIds: ['popup'], hasSidecar: true,
      menuLabel: '待办', menuOrder: 10, menuIcon: null, settingsEntries: [], defaultWindow: 'popup', compatible: true,
    }])
    vi.mocked(pluginApi.catalog).mockResolvedValueOnce({
      directory: 'C:\\app\\official', error: null, problems: [],
      entries: [{ ...todoEntry, action: 'repair', installable: true, installedVersion: '0.4.0' }],
    })
    render(<PluginStoreView />)
    expect(await screen.findByText('文件已修改，需重装')).toBeTruthy()
    fireEvent.click(screen.getByRole('tab', { name: /插件商店/ }))
    expect(await screen.findByRole('button', { name: '修复安装' })).toBeTruthy()
  })

  it('已安装更高版本时不允许降级', async () => {
    vi.mocked(pluginApi.catalog).mockResolvedValueOnce({
      directory: 'C:\\app\\official', error: null, problems: [],
      entries: [{ ...todoEntry, action: 'downgrade', installable: false, reason: '已安装更高版本 v0.5.0', installedVersion: '0.5.0' }],
    })
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    expect(await screen.findByText('已安装更高版本 v0.5.0')).toBeTruthy()
    expect(screen.queryByRole('button', { name: '更新到 v0.4.0' })).toBeNull()
  })

  it('旧版本保留时可回滚', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.3.0', source: 'local', integrity: 'ok',
      installedAt: 0, entryUi: 'ui/index.html', windowIds: ['popup', 'management'],
      hasSidecar: true, menuLabel: '待办', menuOrder: 10, menuIcon: null, settingsEntries: [], defaultWindow: 'popup', compatible: true,
      previousVersion: '0.4.0',
    }])
    render(<PluginStoreView />)
    await screen.findByText('本地安装 · 未验证')
    const rollback = screen.getByRole('button', { name: '回滚到 v0.4.0' })
    fireEvent.click(rollback)
    fireEvent.click(screen.getByRole('button', { name: '确认回滚到 v0.4.0' }))
    await waitFor(() => expect(pluginApi.rollback).toHaveBeenCalledWith('com.desktopcompanion.todo'))
  })
})
