// 展开内容的摆放：在桌宠上方或下方选空间够用的一侧，上下都不够时放左侧。
// 输入均为同窗内的逻辑像素；桌宠占 128×128。

export interface PopupBox { left: number; top: number; width: number; height: number }

const PET = 128
const GAP = 12

type Surface = { width: number; height: number; petX: number; petY: number }

/**
 * 在桌宠上方或下方贴着放一个块，宽度不超过 maxWidth，高度不超过 maxHeight。
 * 一侧放得下 minHeight 就用那一侧（优先空间大的）；上下都放不下时放到桌宠左侧。
 */
export function attachedBox(surface: Surface, maxWidth: number, minHeight: number, maxHeight = Infinity): PopupBox {
  const width = Math.min(maxWidth, surface.width - GAP * 2)
  // 和桌宠右边缘对齐，不出窗口。
  const left = Math.max(GAP, Math.min(surface.petX + PET - width, surface.width - GAP - width))
  const above = surface.petY - GAP * 2
  const below = surface.height - surface.petY - PET - GAP * 2
  const useAbove = above >= minHeight && (above >= below || below < minHeight)
  if (useAbove) {
    const height = Math.min(maxHeight, above)
    return { left, top: surface.petY - GAP - height, width, height }
  }
  if (below >= minHeight) {
    return { left, top: surface.petY + PET + GAP, width, height: Math.min(maxHeight, below) }
  }
  // 上下都不够：放在桌宠左侧，用满高度。
  const side = Math.max(surface.petX - GAP * 2, 0)
  return { left: GAP, top: GAP, width: Math.min(maxWidth, Math.max(side, 120)), height: Math.min(maxHeight, surface.height - GAP * 2) }
}

/**
 * 菜单和设置要拿到设计尺寸。原生 surface 只比它们宽 0–4px，所以边距按可用空间收缩，
 * 否则 200px 菜单会被压成 176px、320px 设置会被压成 300px。垂直方向优先留 12px，
 * 空间不够时贴着窗口边缘，但绝不越界。
 */
function fittedBox(surface: Surface, maxWidth: number, height: number): PopupBox {
  const width = Math.min(maxWidth, surface.width)
  const inset = Math.min(GAP, Math.max(0, (surface.width - width) / 2))
  const maxLeft = Math.max(inset, surface.width - inset - width)
  const left = Math.max(inset, Math.min(surface.petX + PET - width, maxLeft))
  const spaceAbove = surface.petY
  const spaceBelow = surface.height - surface.petY - PET
  const preferredTop = spaceAbove >= spaceBelow
    ? surface.petY - GAP - height
    : surface.petY + PET + GAP
  const top = Math.max(0, Math.min(surface.height - height, preferredTop))
  return { left, top, width, height }
}

export const MENU_SIZE = { width: 200, height: 240 }
export const SETTINGS_SIZE = { width: 320, height: 292 }
/** 插件贡献的一行设置项高度：46px 行 + 8px 上边距，与 `.pet-settings__model-row` 一致。 */
export const SETTINGS_ROW_HEIGHT = 54

export function menuBox(s: Surface, itemCount = 3): PopupBox {
  // head + divider + padding 55px, then 40px per row. Rows beyond the base
  // three (one plugin + plugin store + settings) grow the popup instead of
  // being clipped.
  const height = Math.max(160, 55 + itemCount * 40)
  return fittedBox(s, MENU_SIZE.width, height)
}
/** 设置浮层：基线 292px 已含一条插件行，多出的插件行每行加 54px。 */
export const settingsBox = (s: Surface, pluginRows = 1): PopupBox =>
  fittedBox(s, SETTINGS_SIZE.width, SETTINGS_SIZE.height + SETTINGS_ROW_HEIGHT * Math.max(0, pluginRows - 1))
/** 待办浮层用满所在一侧的高度，至少 300px，不够就放左侧。 */
export const popupBox = (s: Surface) => attachedBox(s, 396, 300)
