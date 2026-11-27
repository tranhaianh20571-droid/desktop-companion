import { describe, expect, it } from 'vitest'
import { MENU_SIZE, SETTINGS_SIZE, menuBox, popupBox, settingsBox } from './popupLayout'

const inside = (box: { left: number; top: number; width: number; height: number }, s: { width: number; height: number }) =>
  box.left >= 0 && box.top >= 0 && box.left + box.width <= s.width && box.top + box.height <= s.height

describe('桌宠右键菜单摆放', () => {
  it('原生 surface 与菜单同宽时贴左边；上方空间不足就尽量靠上，仍完整在窗口内', () => {
    const s = { width: 200, height: 284, petX: 72, petY: 156 }
    const box = menuBox(s)
    expect(box).toEqual({ left: 0, top: 0, width: MENU_SIZE.width, height: 175 })
    expect(inside(box, s)).toBe(true)
  })
  it('桌宠贴近屏幕上沿时放在下方，空间不足时贴住窗口下沿', () => {
    const s = { width: 200, height: 284, petX: 72, petY: 0 }
    const box = menuBox(s)
    expect(box).toEqual({ left: 0, top: 109, width: MENU_SIZE.width, height: 175 })
    expect(inside(box, s)).toBe(true)
  })
})

describe('设置浮层摆放', () => {
  it('完整放在桌宠上方或下方，不出窗口', () => {
    const s = { width: 324, height: 492, petX: 196 }
    expect(settingsBox({ ...s, petY: 0 })).toEqual({ left: 2, top: 140, width: SETTINGS_SIZE.width, height: SETTINGS_SIZE.height })
    expect(settingsBox({ ...s, petY: 364 })).toEqual({ left: 2, top: 60, width: SETTINGS_SIZE.width, height: SETTINGS_SIZE.height })
    for (const petY of [0, 364]) {
      const box = settingsBox({ ...s, petY })
      expect(box.height).toBe(SETTINGS_SIZE.height)
      expect(inside(box, s)).toBe(true)
    }
  })
})

describe('待办浮层摆放', () => {
  it('桌宠在右下角时浮层放在上方，用满上方空间', () => {
    expect(popupBox({ width: 420, height: 620, petX: 292, petY: 492 })).toEqual({ left: 12, top: 12, width: 396, height: 468 })
  })
  it('桌宠贴近屏幕上沿时浮层放在下方', () => {
    const box = popupBox({ width: 420, height: 620, petX: 292, petY: 0 })
    expect(box.top).toBe(140)
    expect(box.height).toBe(468)
  })
  it('上下都不够时放在左侧，用满整个高度', () => {
    expect(popupBox({ width: 420, height: 620, petX: 292, petY: 227 })).toEqual({ left: 12, top: 12, width: 268, height: 596 })
  })
  it('浮层始终在窗口内', () => {
    for (const petY of [0, 100, 227, 300, 492]) for (const petX of [0, 150, 292]) {
      const s = { width: 420, height: 620, petX, petY }
      const box = popupBox(s)
      expect(box.left).toBeGreaterThanOrEqual(0)
      expect(box.top).toBeGreaterThanOrEqual(0)
      expect(box.left + box.width).toBeLessThanOrEqual(420)
    }
  })
})
