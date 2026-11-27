// 插件协议类型（草案 §7.2）。插件描述对象是插件向壳层声明能力的唯一契约。
// 约束：插件不能直接操作 Tauri 窗口对象，只能通过壳层受控接口（shellApi）调用。

import type { ComponentType } from 'react'

/** 插件贡献的台词（可选，第一阶段不接模型）。 */
export interface QuipContribution {
  theme: 'daily' | 'nudge' | 'tease' | 'cheer'
  lines: string[]
}

/** 插件设置项默认值，按插件 id 隔离存储。 */
export type PluginSettings = Record<string, string | number | boolean>

/** 壳层提供给插件的受控能力。插件拿不到窗口句柄，只能走这里。 */
export interface PluginShellApi {
  openPanel(pluginId: string): Promise<void>
  closePanel(): Promise<void>
  notify(message: string): void
  getSetting(pluginId: string, key: string): string | number | boolean | undefined
}

export interface PetPlugin {
  /** 唯一标识，如 example / noticehub。只允许 ascii 字母数字、下划线、连字符。 */
  id: string
  /** 右键菜单显示名。 */
  name: string
  /** 菜单和面板用的图标（emoji 或字符，第一阶段不引入图标库）。 */
  icon: string
  /** 菜单排序，越小越靠前。 */
  menuOrder: number
  /** 打开面板后渲染的组件。 */
  Panel: ComponentType<PanelProps>
  /** 插件自己的设置默认值（可选）。 */
  settings?: PluginSettings
  /** 是否显示菜单项：布尔值或函数（可选，默认 true）。 */
  enabled?: boolean | (() => boolean)
  /** 贡献的台词（可选）。 */
  quips?: QuipContribution[]
}

/** 传给插件面板组件的受控接口。 */
export interface PanelProps {
  api: PluginShellApi
  pluginId: string
}
