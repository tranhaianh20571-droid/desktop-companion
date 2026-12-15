import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

// 这些资源优化约束依赖真实 CSS（jsdom 不执行布局/合成），所以直接校验样式表契约：
// 光晕不实时模糊、犯困停止循环动画、透明窗浮层不写无效 backdrop-filter、保留 reduced-motion。
const css = readFileSync(new URL('../styles.css', import.meta.url), 'utf8')
const source = css.replace(/\/\*[\s\S]*?\*\//g, '')
const blocks = [...source.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((match) => ({
  selector: match[1].trim(),
  body: match[2],
}))

describe('桌宠窗样式资源契约', () => {
  it('灯笼鱼光晕不用实时模糊滤镜，改用多停点径向渐变且渐隐在窗口边界内', () => {
    const lureRules = blocks.filter((block) => /\.pet-lure(?![-\w])/.test(block.selector))
    expect(lureRules.length).toBeGreaterThan(0)
    for (const rule of lureRules) {
      expect(rule.body).not.toMatch(/(?:^|;)\s*filter\s*:/)
      expect(rule.body).not.toContain('blur(')
    }
    const base = lureRules.find((rule) => rule.body.includes('radial-gradient'))
    expect(base).toBeTruthy()
    expect(base!.body).toMatch(/background:\s*radial-gradient\(circle,/)
    const stops = [...base!.body.matchAll(/rgba\(([^)]+)\)\s+(\d+(?:\.\d+)?)%/g)]
    expect(stops.length).toBeGreaterThanOrEqual(4)
    const [channels, percent] = [stops[stops.length - 1][1], Number(stops[stops.length - 1][2])]
    expect(Number(channels.split(',')[3])).toBe(0)
    expect(percent).toBeLessThanOrEqual(68)
    expect(base!.body).not.toMatch(/(?:^|;)\s*filter\s*:/)
  })

  it('犯困状态同时停止宠物主体与光晕的循环动画', () => {
    const sleepyRules = blocks.filter(
      (block) => /sleepy/.test(block.selector) && /animation\s*:\s*none/.test(block.body),
    )
    expect(sleepyRules.length).toBeGreaterThan(0)
    const selectors = sleepyRules.map((rule) => rule.selector).join('\n')
    expect(selectors).toMatch(/\.pet-body--sleepy|\.pet-body\[data-mood=["']?sleepy["']?\]/)
    expect(selectors).toMatch(/\.pet-lure/)
  })

  it('菜单、设置与同窗面板不再使用无效的 backdrop-filter，并保留奶白渐变、边框高光与噪点', () => {
    expect(source).not.toMatch(/(?:^|[;{\s])(?:-webkit-)?backdrop-filter\s*:/i)
    for (const selector of ['.ctx-menu', '.pet-settings', '.pet-panel']) {
      const declarations = blocks
        .filter((block) => block.selector.split(',').map((part) => part.trim()).includes(selector))
        .map((block) => block.body)
        .join('\n')
      expect(declarations).toMatch(/background:\s*linear-gradient\(160deg,\s*var\(--glass-fill\),\s*var\(--glass-fill-2\)\)/)
      expect(declarations).toMatch(/box-shadow:[^;]*inset 0 1px 0/)
    }
    const noise = blocks.find((block) => block.selector.includes('.ctx-menu::after') && block.selector.includes('.pet-settings::after'))
    expect(noise).toBeTruthy()
    expect(noise!.body).toContain('feTurbulence')
  })

  it('保留 prefers-reduced-motion: reduce 的静止规则', () => {
    expect(source).toMatch(
      /@media\s*\(prefers-reduced-motion:\s*reduce\)\s*\{\s*\.pet-body\s*,\s*\.pet-lure\s*\{[^}]*animation:\s*none;\s*\}\s*\.pet-lure\s*\{[^}]*transition:\s*none;\s*\}/,
    )
  })
})
