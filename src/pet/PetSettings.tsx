import {
  ChatIcon, ChevronRightIcon, CloseIcon, ExitIcon, LockClosedIcon, LockOpenIcon, SparkleIcon, TodoIcon,
} from './PetIcons'
import { SeaAmbient } from '@/components/SeaAmbient'
import whaleSprite from './sprites/whale.png'

/** 插件通过清单贡献到设置浮层的一行：图标 + 文字，点击打开该插件的某个窗口。 */
export interface SettingsRow {
  id: string
  label: string
  /** 插件自带图标的 data URL；为 null 时用宿主默认图标。 */
  icon: string | null
  open: () => void
}

interface Props {
  locked: boolean
  showQuips: boolean
  pluginRows: SettingsRow[]
  onToggleLock: () => void
  onToggleQuips: () => void
  onOpenModel: () => void
  onQuit: () => void
  onClose: () => void
}

export function PetSettings({ locked, showQuips, pluginRows, onToggleLock, onToggleQuips, onOpenModel, onQuit, onClose }: Props) {
  return (
    <section className="pet-panel pet-settings" aria-label="设置" onKeyDown={(event) => {
      if (event.key === 'Escape') { event.stopPropagation(); onClose() }
    }}>
      <div className="pet-settings__sea" aria-hidden="true">
        <span className="pet-settings__wave pet-settings__wave--far" />
        <span className="pet-settings__wave pet-settings__wave--near" />
        <span className="pet-settings__bubble pet-settings__bubble--a" />
        <span className="pet-settings__bubble pet-settings__bubble--b" />
      </div>
      <SeaAmbient />

      <header className="pet-settings__head">
        <span className="pet-settings__avatar" aria-hidden="true">
          <img src={whaleSprite} alt="" draggable={false} />
        </span>
        <h1>设置</h1>
        <button className="pet-settings__close" type="button" aria-label="关闭设置" title="关闭设置" onClick={onClose}>
          <CloseIcon />
        </button>
      </header>

      <div className="pet-settings__body">
        <div className="pet-settings__group">
          <label className="pet-settings__switch-row" title="开启后小鲸鱼固定在桌面，不能拖动">
            {locked
              ? <LockClosedIcon className="pet-settings__row-icon" />
              : <LockOpenIcon className="pet-settings__row-icon" />}
            <span className="pet-settings__row-title">锁定位置</span>
            <input className="pet-settings__switch" type="checkbox" role="switch"
              aria-label="锁定位置" checked={locked} onChange={onToggleLock} />
          </label>
          <label className="pet-settings__switch-row" title="关闭后左键点击小鲸鱼不说话">
            <ChatIcon className="pet-settings__row-icon" />
            <span className="pet-settings__row-title">点击说话</span>
            <input className="pet-settings__switch" type="checkbox" role="switch"
              aria-label="点击说话" checked={showQuips} onChange={onToggleQuips} />
          </label>
        </div>

        <button className="pet-settings__model-row" type="button" title="打开模型设置窗口" onClick={onOpenModel}>
          <SparkleIcon className="pet-settings__model-icon" />
          <span className="pet-settings__model-title">模型设置…</span>
          <ChevronRightIcon className="pet-settings__chevron" />
        </button>

        {pluginRows.map((row) => (
          <button key={row.id} className="pet-settings__model-row pet-settings__plugin-row" type="button"
            title={row.label} onClick={row.open}>
            {row.icon
              ? <img className="pet-settings__plugin-icon" src={row.icon} alt="" draggable={false} />
              : <TodoIcon className="pet-settings__model-icon" />}
            <span className="pet-settings__model-title">{row.label}</span>
            <ChevronRightIcon className="pet-settings__chevron" />
          </button>
        ))}

        <div className="pet-settings__quit-block">
          <button className="pet-settings__quit" type="button" onClick={onQuit}>
            <ExitIcon />
            <span>退出桌宠</span>
          </button>
        </div>
      </div>
    </section>
  )
}
