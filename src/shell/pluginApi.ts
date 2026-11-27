// Typed IPC for the installed-plugin registry and the embedded official catalog.
// The pet menu and the plugin manager both go through this module.

import { invoke } from '@tauri-apps/api/core'

/** 插件贡献到桌宠设置浮层的一行：点击打开该插件的一个窗口。 */
export interface PluginSettingsEntry {
  /** `插件id#窗口id`，用作 React key。 */
  id: string
  label: string
  /** 插件自带图标的 data URL；没提供时为 null。 */
  icon: string | null
  window: string
  order: number
}

export interface PluginInfo {
  id: string
  name: string
  version: string
  source: string
  installedAt: number
  entryUi: string
  windowIds: string[]
  hasSidecar: boolean
  menuLabel: string
  menuOrder: number
  /** 插件自带菜单图标的 data URL；没提供时为 null，前端用默认图标。 */
  menuIcon: string | null
  defaultWindow: string | null
  /** `contributes.menu.window`；有这个值时菜单打开它，否则用 defaultWindow。 */
  menuWindow?: string | null
  /** `engines.pet` 与当前宿主不匹配时为 false，菜单不显示该插件。 */
  compatible: boolean
  reason?: string | null
  previousVersion?: string | null
  settingsEntries: PluginSettingsEntry[]
}

export interface StoreEntry {
  id: string
  name: string
  version: string
  summary: string
  official: boolean
  installable: boolean
  permissions: string[]
  windowIds: string[]
}

export const pluginApi = {
  list: () => invoke<PluginInfo[]>('plugin_list'),
  open: (pluginId: string, windowId: string) =>
    invoke<string>('plugin_open_window', { pluginId, windowId }),
  installLocal: (zipPath: string) =>
    invoke<PluginInfo>('plugin_install_local', { zipPath }),
  uninstall: (pluginId: string) => invoke<void>('plugin_uninstall', { pluginId }),
  rollback: (pluginId: string) => invoke<PluginInfo>('plugin_rollback', { pluginId }),
  catalog: () => invoke<StoreEntry[]>('plugin_store_catalog'),
  installOfficial: (pluginId: string) =>
    invoke<PluginInfo>('plugin_store_install', { pluginId }),
  openStore: () => invoke<void>('open_plugins_window'),
}
