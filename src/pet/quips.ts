// 固定台词池：第一版离线、可控，不接模型，不写入待办数据。
// 按主题分组；随机时不连续重复同一条。

export type QuipTheme = 'daily' | 'nudge' | 'tease' | 'cheer'

export const QUIPS: Record<QuipTheme, string[]> = {
  daily: [
    '今天也要好好加油呀',
    '我在这里陪着你呢',
    '要不要伸个懒腰？',
    '记得喝水哦',
    '窗外的天气还不错',
  ],
  nudge: [
    '待办看了吗？别拖到最后一刻',
    '截止日期在靠近了',
    '先挑最急的那件做吧',
    '做完一件就轻松一点',
  ],
  tease: [
    '又摸鱼啦？我可都看着呢',
    '这屏保挺好看的（才不是在看）',
    '你确定这不是最后一次刷新？',
  ],
  cheer: [
    '做得漂亮，继续冲！',
    '又搞定一件，厉害了',
    '今天的你超棒的',
  ],
}

const ALL_THEMES = Object.keys(QUIPS) as QuipTheme[]

/** 不连续重复：给定上一条，从池中排除后随机取一条。 */
export function pickQuip(theme: QuipTheme | 'all', previous?: string): string {
  return pickThemedQuip(theme, previous).text
}

/** 同 pickQuip，但同时返回这句台词所属的主题，桌宠据此换表情。 */
export function pickThemedQuip(theme: QuipTheme | 'all', previous?: string): { theme: QuipTheme; text: string } {
  const themes = theme === 'all' ? ALL_THEMES : [QUIPS[theme] ? theme : 'daily' as const]
  const pool = themes.flatMap((t) => QUIPS[t].map((text) => ({ theme: t, text })))
  const candidates = pool.length > 1 && previous ? pool.filter((q) => q.text !== previous) : pool
  const source = candidates.length ? candidates : pool
  return source[Math.floor(Math.random() * source.length)]
}
