// 壳层配置的类型与默认值。与 src-tauri/commands.rs 的 AppConfig 字段一一对应。

export interface WindowPosition {
  x: number
  y: number
}

export interface AppConfig {
  version: number
  opacity: number
  alwaysOnTop: boolean
  /** 鼠标穿透只由托盘控制；桌宠界面不读取它，避免和原生窗口状态不一致。 */
  clickThrough: boolean
  /** 锁定位置：只禁止拖动，仍可点击和右键解锁。 */
  lockPosition: boolean
  showQuips: boolean
}

export const DEFAULT_CONFIG: AppConfig = {
  version: 1,
  opacity: 1,
  alwaysOnTop: true,
  clickThrough: false,
  lockPosition: false,
  showQuips: true,
}

/** 读取配置失败时回退默认值，但不吞掉原因（由调用方记录）。 */
export function withFallback(raw: Partial<AppConfig> | null | undefined): AppConfig {
  if (!raw) return { ...DEFAULT_CONFIG }
  return {
    version: typeof raw.version === 'number' ? raw.version : DEFAULT_CONFIG.version,
    opacity: clampOpacity(raw.opacity),
    alwaysOnTop:
      typeof raw.alwaysOnTop === 'boolean' ? raw.alwaysOnTop : DEFAULT_CONFIG.alwaysOnTop,
    clickThrough:
      typeof raw.clickThrough === 'boolean' ? raw.clickThrough : DEFAULT_CONFIG.clickThrough,
    lockPosition:
      typeof raw.lockPosition === 'boolean' ? raw.lockPosition : DEFAULT_CONFIG.lockPosition,
    showQuips: typeof raw.showQuips === 'boolean' ? raw.showQuips : DEFAULT_CONFIG.showQuips,
  }
}

/** 透明度限制在 0.2–1，避免把宠物调到完全看不见找不回来。 */
export function clampOpacity(value: unknown): number {
  if (typeof value !== 'number' || Number.isNaN(value)) return DEFAULT_CONFIG.opacity
  return Math.min(1, Math.max(0.2, value))
}
