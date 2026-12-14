// Typed IPC for the installed-plugin registry and the embedded official catalog.
// The pet menu and the plugin manager both go through this module.

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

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
  /** `ok`、`modified` 或 `unknown`（旧安装尚未生成文件清单）。 */
  integrity: string
  installedAt: number
  entryUi: string
  windowIds: string[]
  hasSidecar: boolean
  menuLabel: string
  menuOrder: number
  /** 当前运行时显隐；清单里的 `menu.hidden` 是宿主启动时的默认值。 */
  menuHidden?: boolean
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

/** One installable package discovered in the official drop-in directory. */
export interface StoreEntry {
  id: string
  name: string
  version: string
  /** Absolute package path; sent back to `plugin_store_install`. */
  zipPath: string
  sha256: string
  sizeBytes: number
  /** True only when the matching `.sig` verifies against the embedded key. */
  verified: boolean
  installable: boolean
  /** `install` | `update` | `repair` | `same` | `downgrade` | `blocked`. */
  action: string
  reason?: string | null
  permissions: string[]
  windowIds: string[]
  hasSidecar: boolean
  compatible: boolean
  installedVersion?: string | null
}

/** Catalog payload; `error` is separate so the installed list stays usable. */
export interface StoreCatalog {
  directory?: string | null
  error?: string | null
  problems: string[]
  entries: StoreEntry[]
}

export type PluginOpenSource = 'menu' | 'settings' | 'window.open'

export interface PluginMenuChange {
  pluginId: string
  visible: boolean
}

export const pluginApi = {
  list: () => invoke<PluginInfo[]>('plugin_list'),
  open: (pluginId: string, windowId: string, source?: PluginOpenSource) =>
    invoke<string>('plugin_open_window', {
      pluginId,
      windowId,
      ...(source ? { source } : {}),
    }),
  onMenuChanged: (callback: (change: PluginMenuChange) => void): Promise<UnlistenFn> =>
    listen<PluginMenuChange>('plugin-menu-changed', (event) => callback(event.payload)),
  installLocal: (zipPath: string) =>
    invoke<PluginInfo>('plugin_install_local', { zipPath }),
  uninstall: (pluginId: string) => invoke<void>('plugin_uninstall', { pluginId }),
  rollback: (pluginId: string) => invoke<PluginInfo>('plugin_rollback', { pluginId }),
  catalog: () => invoke<StoreCatalog>('plugin_store_catalog'),
  installOfficial: (zipPath: string) =>
    invoke<PluginInfo>('plugin_store_install', { zipPath }),
  openStore: () => invoke<void>('open_plugins_window'),
}
