// 窗口被最小化、锁屏或显示器休眠时，WebView2 会短暂把视口报成 0×0。
// 这类无效值不能当成“视口变大了”，否则缩放会回到 1，128px 的小灯笼鱼会被 91px 的视口裁掉。
export interface PetViewport {
  w: number
  h: number
}

export function readViewport(width: number, height: number): PetViewport | null {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return null
  return { w: width, h: height }
}

// 页面缩放或系统文字缩放会把“布局视口”和“实际看到的视口”拆开：
// innerWidth 可能还是 192，但 visualViewport 只有 91，内容按 192 算就会被裁。
export function readDisplayedViewport(
  layoutWidth: number,
  layoutHeight: number,
  visual?: { width: number; height: number } | null,
): PetViewport | null {
  if (visual) return readViewport(visual.width, visual.height)
  return readViewport(layoutWidth, layoutHeight)
}

export function fitScale(viewport: PetViewport | null, width: number, height: number): number {
  if (!viewport || !(width > 0) || !(height > 0)) return 1
  const scale = Math.min(1, viewport.w / width, viewport.h / height)
  return Number.isFinite(scale) && scale > 0 ? scale : 1
}
