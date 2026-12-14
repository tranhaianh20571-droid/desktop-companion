import { describe, expect, it } from 'vitest'
import { QUIPS, pickQuip, pickThemedQuip } from './quips'

describe('台词池（草案 §7.4：不连续重复）', () => {
  it('上一条存在时，取到的台词不等于上一条', () => {
    const previous = QUIPS.daily[0]
    for (let i = 0; i < 50; i++) {
      expect(pickQuip('daily', previous)).not.toBe(previous)
    }
  })

  it('每个主题池非空', () => {
    for (const pool of Object.values(QUIPS)) {
      expect(pool.length).toBeGreaterThan(0)
    }
  })

  it('all 模式从全部主题取词', () => {
    const all = Object.values(QUIPS).flat()
    for (let i = 0; i < 30; i++) {
      expect(all).toContain(pickQuip('all'))
    }
  })

  it('单条池时允许重复（不能死循环或返回空）', () => {
    const original = QUIPS.daily
    try {
      QUIPS.daily = ['唯一一句']
      expect(pickQuip('daily', '唯一一句')).toBe('唯一一句')
    } finally {
      QUIPS.daily = original
    }
  })

  it('带主题取词：返回的主题与台词所在的池一致', () => {
    for (let i = 0; i < 40; i++) {
      const { theme, text } = pickThemedQuip('all')
      expect(QUIPS[theme]).toContain(text)
    }
  })
})
