import { useEffect, useRef, type ReactNode } from 'react'
import petMark from '@/pet/sprites/lanternfish/mark.png'

/** 菜单行图标：宿主自带的线性 SVG，或插件包里的图片（data URL）。 */
export type MenuIcon = { kind: 'svg'; node: ReactNode } | { kind: 'image'; src: string; alt: string }

export interface MenuItem {
  id: string
  label: string
  icon?: MenuIcon
  /** 主入口：淡蓝底和蓝色图标，但仍保持普通菜单行高度。 */
  primary?: boolean
  onSelect: () => void
}
interface Props { x: number; y: number; items: MenuItem[]; openedWithKeyboard: boolean; onDismiss: () => void }

// 右键菜单：只放少量主入口。右键小灯笼鱼打开，再右键小灯笼鱼或按 Esc 收起。
export function RightClickMenu({ x, y, items, openedWithKeyboard, onDismiss }: Props) {
  const menu = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const panel = menu.current
    if (!panel) return
    const firstItem = openedWithKeyboard ? panel.querySelector<HTMLButtonElement>('[role="menuitem"]') : null
    // 鼠标打开时聚焦菜单本身，仍可直接用方向键或 Esc。
    const initialFocus = firstItem ?? panel
    initialFocus.focus()
  }, [openedWithKeyboard])

  // 已安装插件是异步加载的；键盘打开后列表补齐时，把焦点重新放回第一项，
  // 否则原来的 DOM 节点被替换，焦点会掉回 body。
  const itemKey = items.map((item) => item.id).join('|')
  useEffect(() => {
    if (!openedWithKeyboard) return
    const panel = menu.current
    if (!panel) return
    const active = document.activeElement
    if (active && active !== panel && !active.closest?.('.ctx-menu')) return
    panel.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus()
  }, [itemKey, openedWithKeyboard])

  const focusItem = (index: number) => {
    const buttons = Array.from(menu.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])
    if (!buttons.length) return
    buttons[(index + buttons.length) % buttons.length]?.focus()
  }

  return (
    <div ref={menu} className="ctx-menu" role="menu" aria-label="桌宠功能" tabIndex={-1} style={{ left: x, top: y }}
      onContextMenu={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        const buttons = Array.from(menu.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])
        const index = buttons.indexOf(document.activeElement as HTMLButtonElement)
        if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); onDismiss() }
        else if (event.key === 'ArrowDown') { event.preventDefault(); focusItem(index < 0 ? 0 : index + 1) }
        else if (event.key === 'ArrowUp') { event.preventDefault(); focusItem(index < 0 ? buttons.length - 1 : index - 1) }
        else if (event.key === 'Home') { event.preventDefault(); focusItem(0) }
        else if (event.key === 'End') { event.preventDefault(); focusItem(buttons.length - 1) }
      }}>
      <div className="ctx-menu__head" aria-hidden="true">
        <span className="ctx-menu__avatar"><img src={petMark} alt="" draggable={false} /></span>
        <span className="ctx-menu__name">小灯笼鱼</span>
      </div>
      <div className="ctx-menu__divider" aria-hidden="true" />
      <div className="ctx-menu__items">
        {items.map((item) => (
          <button key={item.id} type="button" role="menuitem"
            className={`ctx-menu__item${item.primary ? ' ctx-menu__item--primary' : ''}`}
            onClick={item.onSelect}>
            {item.icon?.kind === 'image'
              ? <img className="ctx-menu__icon-img" src={item.icon.src} alt={item.icon.alt} draggable={false} />
              : item.icon?.node}
            <span className="ctx-menu__label">{item.label}</span>
          </button>
        ))}
      </div>
    </div>
  )
}
