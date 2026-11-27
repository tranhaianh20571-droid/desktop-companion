// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PetSettings, type SettingsRow } from './PetSettings'

const ICON = 'data:image/svg+xml;base64,PHN2Zy8+'

function renderSettings(pluginRows: SettingsRow[] = []) {
  const props = {
    locked: false,
    showQuips: true,
    onToggleLock: vi.fn(),
    onToggleQuips: vi.fn(),
    onOpenModel: vi.fn(),
    onQuit: vi.fn(),
    onClose: vi.fn(),
  }
  render(<PetSettings {...props} pluginRows={pluginRows} />)
  return props
}

const buttonTexts = () =>
  within(screen.getByRole('region', { name: '设置' }))
    .getAllByRole('button')
    .map((button) => button.getAttribute('aria-label') ?? button.textContent)

afterEach(cleanup)

describe('设置窗口', () => {
  it('只保留一个模型设置入口，点击后打开独立设置；没有插件行时不显示插件入口', () => {
    const props = renderSettings()
    const modelSettings = screen.getByRole('button', { name: '模型设置…' })
    expect(buttonTexts()).toEqual(['关闭设置', '模型设置…', '退出桌宠'])
    fireEvent.click(modelSettings)
    expect(props.onOpenModel).toHaveBeenCalledOnce()
    expect(screen.getByTitle('开启后小鲸鱼固定在桌面，不能拖动')).toBeTruthy()
    expect(screen.getByTitle('关闭后左键点击小鲸鱼不说话')).toBeTruthy()
  })

  it('插件贡献的行显示自带图标和文字，点击调用该行的打开回调', () => {
    const open = vi.fn()
    renderSettings([{ id: 'com.desktopcompanion.todo#management', label: '待办管理', icon: ICON, open }])
    const row = screen.getByRole('button', { name: '待办管理' })
    expect(row.querySelector('img')?.getAttribute('src')).toBe(ICON)
    fireEvent.click(row)
    expect(open).toHaveBeenCalledOnce()
    expect(buttonTexts()).toEqual(['关闭设置', '模型设置…', '待办管理', '退出桌宠'])
  })

  it('插件没提供图标时该行用宿主默认图标', () => {
    renderSettings([{ id: 'com.example.x#main', label: '示例入口', icon: null, open: vi.fn() }])
    const row = screen.getByRole('button', { name: '示例入口' })
    expect(row.querySelector('img')).toBeNull()
    expect(row.querySelector('svg.pet-icon')).not.toBeNull()
  })

  it('多行按传入顺序排列', () => {
    renderSettings([
      { id: 'a', label: '甲', icon: null, open: vi.fn() },
      { id: 'b', label: '乙', icon: null, open: vi.fn() },
    ])
    expect(buttonTexts()).toEqual(['关闭设置', '模型设置…', '甲', '乙', '退出桌宠'])
  })

  it('开关、退出和关闭分别调用现有回调', () => {
    const props = renderSettings()
    fireEvent.click(screen.getByRole('switch', { name: '锁定位置' }))
    fireEvent.click(screen.getByRole('switch', { name: '点击说话' }))
    fireEvent.click(screen.getByRole('button', { name: '退出桌宠' }))
    fireEvent.click(screen.getByRole('button', { name: '关闭设置' }))
    expect(props.onToggleLock).toHaveBeenCalledOnce()
    expect(props.onToggleQuips).toHaveBeenCalledOnce()
    expect(props.onQuit).toHaveBeenCalledOnce()
    expect(props.onClose).toHaveBeenCalledOnce()
  })
})
