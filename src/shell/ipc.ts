// Tauri IPC 的类型安全封装。统一错误格式，集中受控接口。
// 约定：业务层不直接 import @tauri-apps/api，只走这里，以后换窗口实现时不用改调用方。

import { invoke, isTauri } from '@tauri-apps/api/core'
import type { AppConfig, WindowPosition } from './config'
import type { AiResult, AiTask, CoachDays, CoachInsights, CoachSnapshot, ModelSettings, ModelSettingsInput, ConnectionReport, Preview, Template, TemplateInput } from '@/coach/types'

// Review-window and settings-window commands keep native error codes so views can map them.
export function getCoachSnapshot(days: CoachDays, project: string | null, conversation: string | null): Promise<CoachSnapshot> {
  return invoke<CoachSnapshot>('coach_snapshot', { days, project, conversation })
}
export const coachApi = {
  insights: (days: CoachDays, project: string | null, conversation: string | null) =>
    invoke<CoachInsights>('coach_insights', { days, project, conversation }),
  prepare: (task: AiTask) => invoke<Preview>('ai_prepare', { task }),
  send: (id: string, keep: string[]) => invoke<AiResult>('ai_send', { id, keep }),
  discard: (id: string) => invoke<void>('ai_discard', { id }),
  templates: () => invoke<Template[]>('list_templates'),
  saveTemplate: (template: TemplateInput) => invoke<Template>('save_template', { template }),
  deleteTemplate: (id: string) => invoke<void>('delete_template', { id }),
  useTemplate: (id: string) => invoke<void>('use_template', { id }),
  exportTemplates: () => invoke<string>('export_templates'),
  importTemplates: (markdown: string) => invoke<number>('import_templates', { markdown }),
  openSettings: () => invoke<void>('open_settings_window'),
}
export const modelApi = {
  get: () => invoke<ModelSettings>('get_model_settings'),
  save: (settings: ModelSettingsInput) => invoke<ModelSettings>('save_model_settings', { settings }),
  test: (settings: ModelSettingsInput) => invoke<ConnectionReport>('test_model_connection', { settings }),
}

export interface PetSurface {
  mode: 'pet' | 'menu' | 'settings' | 'panel'
  width: number
  height: number
  petX: number
  petY: number
}

export async function setPetSurface(mode: PetSurface['mode'], extraRows = 0): Promise<PetSurface> {
  if (isTauri()) return call<PetSurface>('set_pet_surface', { mode, extraRows })
  const sizes = { pet: [128, 128], menu: [200, 284], settings: [324, 492], panel: [420, 620] }
  const [width, height] = sizes[mode]
  return { mode, width, height, petX: width - 128, petY: height - 128 }
}

export async function requestNoticeHub(base: string, token: string, taskId?: number, action?: string) {
  return call<{ status: number; body: unknown }>('noticehub_request', { base, token, taskId, action })
}
// No renderer-provided URL, file path or token crosses the media boundary.
export async function readTaskMedia(taskId: number, mediaId: string): Promise<string> {
  if (!isTauri() || !Number.isSafeInteger(taskId) || taskId <= 0 || !/^[a-f0-9]{64}$/i.test(mediaId)) throw new Error('媒体不可读取。')
  try {
    const src = await invoke<unknown>('read_task_media', { taskId, mediaId })
    if (typeof src === 'string' && /^data:image\/(?:png|jpeg|gif|webp);base64,[a-zA-Z0-9+/]+=*$/.test(src)) return src
  } catch { /* Never surface native errors, paths or upstream URLs. */ }
  throw new Error('媒体不可读取。')
}
export function openSourceUrl(url: string): Promise<void> {
  return call<void>('open_source_url', { url })
}

export const isNative = isTauri

/** 受控原生接口集合。插件只能通过 shellApi 间接使用，不直接 import @tauri-apps/api。 */
export interface ShellBridge {
  setClickThrough(enabled: boolean): Promise<void>
  saveWindowPosition(pos: WindowPosition): Promise<void>
  loadWindowPosition(): Promise<WindowPosition | null>
  getAppConfig(): Promise<AppConfig>
  setAppConfig(config: AppConfig): Promise<void>
  openPanel(pluginId: string): Promise<void>
  closePanel(): Promise<void>
  quitApp(): Promise<void>
}

/** 把任意异常归一为可读消息，调用方直接展示，不吞错。 */
function toMessage(err: unknown): string {
  if (typeof err === 'string') return err
  if (err instanceof Error) return err.message
  try {
    return JSON.stringify(err)
  } catch {
    return String(err)
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (err) {
    throw new Error(`[${command}] ${toMessage(err)}`)
  }
}

export const bridge: ShellBridge & { openCoachWindow(): Promise<void>; openSettingsWindow(): Promise<void> } = {
  openCoachWindow: () => call<void>('open_coach_window'),
  openSettingsWindow: () => call<void>('open_settings_window'),
  setClickThrough: (enabled) => call<void>('set_click_through', { enabled }),
  saveWindowPosition: (pos) => call<void>('save_window_position', { pos }),
  loadWindowPosition: () => call<WindowPosition | null>('load_window_position'),
  getAppConfig: () => call<AppConfig>('get_app_config'),
  setAppConfig: (config) => call<void>('set_app_config', { config }),
  openPanel: (pluginId) => call<void>('open_panel', { pluginId }),
  closePanel: () => call<void>('close_panel'),
  quitApp: () => call<void>('quit_app'),
}

export interface PetDragOrigin { x: number; y: number; scaleFactor: number }
export const petDrag = {
  begin: () => call<PetDragOrigin>('begin_pet_drag'),
  move: (position: WindowPosition) => call<void>('move_pet_drag', { position }),
  end: () => call<void>('end_pet_drag'),
}

// 窗口原生动作（拖动、投影）通过 @tauri-apps/api/window 的受控包装暴露。
// 只允许壳层调用，插件层禁止 import 本模块以外的 Tauri API。
export const windowActions = {
  /** 开始系统级窗口拖动（按住窗口任意位置拖动）。 */
  startDragging: async (): Promise<void> => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    await getCurrentWindow().startDragging()
  },
}
