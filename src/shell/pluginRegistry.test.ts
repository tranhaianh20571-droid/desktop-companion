import { describe, expect, it } from 'vitest'
import type { PetPlugin } from './pluginTypes'
import { buildRegistry, isPluginEnabled, sortedPlugins, validatePlugins } from './pluginRegistry'

const DummyPanel = () => null

function makePlugin(overrides: Partial<PetPlugin> = {}): PetPlugin {
  return {
    id: 'p1',
    name: '插件一',
    icon: 'x',
    menuOrder: 10,
    Panel: DummyPanel,
    ...overrides,
  }
}

describe('插件注册表（草案 §9.2 #11）', () => {
  it('合法清单校验通过', () => {
    expect(() => validatePlugins([makePlugin()])).not.toThrow()
  })

  it('重复 id 直接报错，不静默覆盖', () => {
    expect(() => validatePlugins([makePlugin({ id: 'dup' }), makePlugin({ id: 'dup' })])).toThrow(
      /重复 id/,
    )
  })

  it('非法 id（含空格/斜杠）报错', () => {
    expect(() => validatePlugins([makePlugin({ id: 'bad id' })])).toThrow(/非法 id/)
    expect(() => validatePlugins([makePlugin({ id: 'a/b' })])).toThrow(/非法 id/)
  })

  it('允许字母数字下划线连字符的 id', () => {
    expect(() =>
      validatePlugins([makePlugin({ id: 'notice-hub_2' })]),
    ).not.toThrow()
  })

  it('缺必填字段（name/icon/menuOrder/Panel）报错', () => {
    expect(() => validatePlugins([makePlugin({ name: '' })])).toThrow(/name/)
    expect(() => validatePlugins([makePlugin({ icon: '' })])).toThrow(/icon/)
    expect(() => validatePlugins([makePlugin({ menuOrder: undefined as never })])).toThrow(/menuOrder/)
    expect(() => validatePlugins([makePlugin({ Panel: undefined as never })])).toThrow(/Panel/)
  })

  it('按 menuOrder 升序排序，稳定保持同级顺序', () => {
    const a = makePlugin({ id: 'a', menuOrder: 20 })
    const b = makePlugin({ id: 'b', menuOrder: 10 })
    const c = makePlugin({ id: 'c', menuOrder: 20 })
    expect(sortedPlugins([a, b, c]).map((p) => p.id)).toEqual(['b', 'a', 'c'])
  })

  it('enabled 布尔与函数都支持，函数抛错视为禁用', () => {
    expect(isPluginEnabled(makePlugin())).toBe(true)
    expect(isPluginEnabled(makePlugin({ enabled: false }))).toBe(false)
    expect(isPluginEnabled(makePlugin({ enabled: () => true }))).toBe(true)
    expect(isPluginEnabled(makePlugin({ enabled: () => false }))).toBe(false)
    expect(isPluginEnabled(makePlugin({ enabled: () => { throw new Error('x') } }))).toBe(false)
  })

  it('buildRegistry 校验并过滤掉禁用插件', () => {
    const list = [
      makePlugin({ id: 'on', menuOrder: 1, enabled: true }),
      makePlugin({ id: 'off', menuOrder: 2, enabled: false }),
    ]
    expect(buildRegistry(list).map((p) => p.id)).toEqual(['on'])
  })

  it('buildRegistry 遇到重复 id 抛错', () => {
    expect(() =>
      buildRegistry([makePlugin({ id: 'x' }), makePlugin({ id: 'x' })]),
    ).toThrow(/重复 id/)
  })
})
