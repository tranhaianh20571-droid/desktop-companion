// 点击与拖动的阈值判断：按下后移动超过阈值算拖动，否则算左键点击。
// 纯函数，便于单测锁住行为（草案 §7.4、验收 §9.5「点击与拖动阈值区分」）。

export const DEFAULT_DRAG_THRESHOLD_PX = 6

export interface Point {
  x: number
  y: number
}

/** 返回两点欧氏距离。 */
export function distance(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y)
}

/** 移动距离超过阈值即判定为拖动。 */
export function isDrag(
  start: Point,
  current: Point,
  threshold: number = DEFAULT_DRAG_THRESHOLD_PX,
): boolean {
  return distance(start, current) > threshold
}

/** 未达阈值视为点击。与 isDrag 取反，但单独提供以便测试直接锁住点击语义。 */
export function isClick(
  start: Point,
  current: Point,
  threshold: number = DEFAULT_DRAG_THRESHOLD_PX,
): boolean {
  return !isDrag(start, current, threshold)
}
