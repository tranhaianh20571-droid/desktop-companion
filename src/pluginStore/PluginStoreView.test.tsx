// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PluginStoreView } from './PluginStoreView'
import { pluginApi } from '@/shell/pluginApi'

vi.mock('@/shell/pluginApi', () => ({
  pluginApi: {
    list: vi.fn(async () => []),
    open: vi.fn(async () => 'plugin-popup'),
    installLocal: vi.fn(async () => ({ id: 'local.plugin', name: '本地插件' })),
    uninstall: vi.fn(async () => undefined),
    rollback: vi.fn(async () => ({ id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0' })),
    catalog: vi.fn(async () => [{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0',
      summary: '把本机群务台的通知整理成待办。', official: true, installable: true,
      permissions: ['本机程序（sidecar）', '只读管理页'], windowIds: ['popup', 'management'],
    }]),
    installOfficial: vi.fn(async () => ({ id: 'com.desktopcompanion.todo', name: '待办' })),
    openStore: vi.fn(async () => undefined),
  },
}))

afterEach(() => { cleanup(); vi.clearAllMocks() })

describe('插件商店', () => {
  it('商店收录官方待办并可安装', async () => {
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    await screen.findByText('待办')
    const install = await screen.findByRole('button', { name: '安装' })
    fireEvent.click(install)
    await waitFor(() => expect(pluginApi.installOfficial).toHaveBeenCalledWith('com.desktopcompanion.todo'))
  })

  it('已安装插件显示打开和卸载，卸载需要二次确认', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.4.0', source: 'official',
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

  it('旧版本保留时可回滚，商店提供更新入口', async () => {
    vi.mocked(pluginApi.list).mockResolvedValue([{
      id: 'com.desktopcompanion.todo', name: '待办', version: '0.3.0', source: 'local',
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

    fireEvent.click(screen.getByRole('tab', { name: /插件商店/ }))
    expect(await screen.findByText('当前 v0.3.0')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '更新到 v0.4.0' }))
    await waitFor(() => expect(pluginApi.installOfficial).toHaveBeenCalledWith('com.desktopcompanion.todo'))
  })

  it('本地 zip 安装把路径交给宿主', async () => {
    render(<PluginStoreView />)
    fireEvent.click(await screen.findByRole('tab', { name: /插件商店/ }))
    const input = screen.getByLabelText('本地插件 zip 路径')
    fireEvent.change(input, { target: { value: 'C:\\tmp\\plugin.zip' } })
    fireEvent.click(screen.getByRole('button', { name: '安装 zip' }))
    await waitFor(() => expect(pluginApi.installLocal).toHaveBeenCalledWith('C:\\tmp\\plugin.zip'))
  })
})
