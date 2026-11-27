import { describe, expect, it } from 'vitest'
import { DEFAULT_CONFIG, clampOpacity, withFallback } from './config'

describe('配置回退与边界（草案 §7.5）', () => {
  it('空配置回退到默认值', () => {
    expect(withFallback(null)).toEqual(DEFAULT_CONFIG)
    expect(withFallback(undefined)).toEqual(DEFAULT_CONFIG)
  })

  it('部分字段缺失时逐项回退', () => {
    const result = withFallback({ version: 2, showQuips: false })
    expect(result.version).toBe(2)
    expect(result.showQuips).toBe(false)
    expect(result.opacity).toBe(DEFAULT_CONFIG.opacity)
    expect(result.alwaysOnTop).toBe(DEFAULT_CONFIG.alwaysOnTop)
  })

  it('透明度被夹在 0.2–1，防止宠物调到完全不可见', () => {
    expect(clampOpacity(0.05)).toBe(0.2)
    expect(clampOpacity(2)).toBe(1)
    expect(clampOpacity(0.5)).toBe(0.5)
  })

  it('非数字透明度回退默认值', () => {
    expect(clampOpacity('x')).toBe(DEFAULT_CONFIG.opacity)
    expect(clampOpacity(NaN)).toBe(DEFAULT_CONFIG.opacity)
  })

  it('不修改传入对象（纯函数）', () => {
    const raw = { version: 3 }
    withFallback(raw)
    expect(raw).toEqual({ version: 3 })
  })
})
