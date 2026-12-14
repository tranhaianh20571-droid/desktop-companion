// 小灯笼鱼的表情。第一版只由宿主自己的交互驱动：说话时按台词主题换表情，闲置久了犯困。
// 宿主不知道待办数量；按待办驱动提醒/夸奖属于插件契约改动，另行立项。
import type { QuipTheme } from './quips'
import idle from './sprites/lanternfish/idle.png'
import sleepy from './sprites/lanternfish/sleepy.png'
import alert from './sprites/lanternfish/alert.png'
import cheer from './sprites/lanternfish/cheer.png'
import tease from './sprites/lanternfish/tease.png'

export type Mood = 'idle' | 'sleepy' | 'alert' | 'cheer' | 'tease'

interface MoodLook {
  src: string
  /** 灯泡中心在图里的位置（百分比），光晕跟着它走。 */
  lureX: number
  lureY: number
  /** 光晕亮度：提醒最亮，犯困几乎熄灭。 */
  glow: number
}

export const MOODS: Record<Mood, MoodLook> = {
  idle: { src: idle, lureX: 15.6, lureY: 31.9, glow: 0.3 },
  sleepy: { src: sleepy, lureX: 12.8, lureY: 36.5, glow: 0.12 },
  alert: { src: alert, lureX: 19.1, lureY: 31.9, glow: 0.88 },
  cheer: { src: cheer, lureX: 15.8, lureY: 31.1, glow: 0.58 },
  tease: { src: tease, lureX: 15.6, lureY: 32.2, glow: 0.36 },
}

const THEME_MOOD: Record<QuipTheme, Mood> = {
  daily: 'idle',
  nudge: 'alert',
  tease: 'tease',
  cheer: 'cheer',
}

export function moodForTheme(theme: QuipTheme): Mood {
  return THEME_MOOD[theme]
}

/** 多久没有交互就犯困。 */
export const SLEEP_AFTER_MS = 60_000
/** 说完话后保持表情多久再回到待机，和气泡消失时间一致。 */
export const MOOD_HOLD_MS = 3200
