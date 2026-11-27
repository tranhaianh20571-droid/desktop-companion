// 壳层提供给插件的受控能力（草案 §7.2）。
// 插件只拿到这个对象，拿不到 Tauri 窗口句柄，以后换窗口实现插件不用改。

import { bridge } from './ipc'
import type { PluginShellApi, PetPlugin } from './pluginTypes'

/** notify 的回调由壳层注入（桌宠气泡 / 面板提示），避免插件直接操作 DOM。 */
export type NotifyHandler = (message: string) => void

/**
 * 构建插件可见的受控接口。
 * @param plugins 已校验的插件清单（用于取 settings 默认值）
 * @param savedSettings 已保存的插件设置（按 pluginId 分组）
 * @param notify 通知回调
 */
export function createShellApi(
  plugins: PetPlugin[],
  savedSettings: Record<string, Record<string, string | number | boolean>>,
  notify: NotifyHandler,
  navigation: Pick<PluginShellApi, 'openPanel' | 'closePanel'> = {
    openPanel: (id) => bridge.openPanel(id), closePanel: () => bridge.closePanel(),
  },
): PluginShellApi {
  const defaults = new Map<string, PetPlugin['settings']>()
  for (const plugin of plugins) {
    defaults.set(plugin.id, plugin.settings ?? {})
  }

  return {
    openPanel: navigation.openPanel,
    closePanel: navigation.closePanel,
    notify,
    getSetting: (pluginId, key) => {
      const saved = savedSettings[pluginId]
      if (saved && key in saved) return saved[key]
      return defaults.get(pluginId)?.[key]
    },
  }
}
