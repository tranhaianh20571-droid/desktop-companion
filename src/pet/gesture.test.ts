import { describe, expect, it } from 'vitest'
import { DEFAULT_DRAG_THRESHOLD_PX, distance, isClick, isDrag } from './gesture'

describe('点击与拖动阈值判断（草案 §7.4 / 验收 §9.5）', () => {
  const start = { x: 100, y: 100 }

  it('距离计算使用欧氏距离', () => {
    expect(distance(start, { x: 103, y: 104 })).toBe(5)
  })

  it('位移未超过阈值算点击，不算拖动', () => {
    const end = { x: 104, y: 100 } // 位移 4 < 6
    expect(isDrag(start, end)).toBe(false)
    expect(isClick(start, end)).toBe(true)
  })

  it('位移正好等于阈值不算拖动（严格大于才算）', () => {
    const end = { x: 106, y: 100 }
    expect(isDrag(start, end)).toBe(false)
  })

  it('位移超过阈值算拖动，不算点击', () => {
    const end = { x: 107, y: 100 } // 位移 7 > 6
    expect(isDrag(start, end)).toBe(true)
    expect(isClick(start, end)).toBe(false)
  })

  it('斜向位移按直线距离判断', () => {
    expect(isDrag(start, { x: 104, y: 104 })).toBe(false) // ≈5.66
    expect(isDrag(start, { x: 105, y: 105 })).toBe(true) // ≈7.07
  })

  it('自定义阈值生效', () => {
    expect(isDrag(start, { x: 103, y: 100 }, 2)).toBe(true)
    expect(isDrag(start, { x: 103, y: 100 }, 10)).toBe(false)
  })

  it('阈值常量为 6px', () => {
    expect(DEFAULT_DRAG_THRESHOLD_PX).toBe(6)
  })
})
