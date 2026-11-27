import { describe, expect, it, vi } from 'vitest'
import type { PetPlugin } from './pluginTypes'
import { createShellApi } from './shellApi'

const DummyPanel = () => null

const plugin: PetPlugin = {
  id: 'ex',
  name: '示例',
  icon: 'x',
  menuOrder: 1,
  Panel: DummyPanel,
  settings: { greeting: '默认你好', count: 3 },
}

describe('插件受控接口 getSetting（草案 §7.2）', () => {
  it('无已保存值时返回插件 settings 默认值', () => {
    const api = createShellApi([plugin], {}, vi.fn())
    expect(api.getSetting('ex', 'greeting')).toBe('默认你好')
    expect(api.getSetting('ex', 'count')).toBe(3)
  })

  it('已保存值覆盖默认值', () => {
    const api = createShellApi([plugin], { ex: { greeting: '已保存' } }, vi.fn())
    expect(api.getSetting('ex', 'greeting')).toBe('已保存')
    expect(api.getSetting('ex', 'count')).toBe(3)
  })

  it('不存在的插件或键返回 undefined', () => {
    const api = createShellApi([plugin], {}, vi.fn())
    expect(api.getSetting('nope', 'x')).toBeUndefined()
    expect(api.getSetting('ex', 'missing')).toBeUndefined()
  })

  it('notify 走注入的回调，不直接操作 DOM', () => {
    const notify = vi.fn()
    const api = createShellApi([plugin], {}, notify)
    api.notify('hi')
    expect(notify).toHaveBeenCalledWith('hi')
  })
})
