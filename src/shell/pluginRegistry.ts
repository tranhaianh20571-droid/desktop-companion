// 插件注册表（草案 §9.2 #11）：插件协议的执行点。
// 重复 id、缺字段、非法 id 直接报错，不静默覆盖或跳过。

import type { PetPlugin } from './pluginTypes'

const ID_RE = /^[a-zA-Z0-9_-]+$/

/** 校验插件清单：id 合法且唯一、必填字段齐全。有错就抛，不静默。 */
export function validatePlugins(plugins: PetPlugin[]): void {
  const seen = new Set<string>()
  const problems: string[] = []
  for (const plugin of plugins) {
    if (!plugin || typeof plugin !== 'object') {
      problems.push('存在空插件项')
      continue
    }
    if (!plugin.id || !ID_RE.test(plugin.id)) {
      problems.push(`非法 id：${String(plugin.id)}（只允许字母数字、_、-）`)
      continue
    }
    if (seen.has(plugin.id)) {
      problems.push(`重复 id：${plugin.id}`)
    }
    seen.add(plugin.id)
    if (!plugin.name || typeof plugin.name !== 'string') {
      problems.push(`${plugin.id} 缺少 name`)
    }
    if (!plugin.icon || typeof plugin.icon !== 'string') {
      problems.push(`${plugin.id} 缺少 icon`)
    }
    if (typeof plugin.menuOrder !== 'number') {
      problems.push(`${plugin.id} 缺少 menuOrder`)
    }
    if (typeof plugin.Panel !== 'function') {
      problems.push(`${plugin.id} 缺少 Panel 组件`)
    }
  }
  if (problems.length) {
    throw new Error(`插件注册表校验失败：${problems.join('；')}`)
  }
}

/** 按 menuOrder 升序排列（稳定排序，保持清单顺序作为同级次序）。 */
export function sortedPlugins(plugins: PetPlugin[]): PetPlugin[] {
  return plugins
    .map((plugin, index) => ({ plugin, index }))
    .sort((a, b) => a.plugin.menuOrder - b.plugin.menuOrder || a.index - b.index)
    .map(({ plugin }) => plugin)
}

/** 计算插件是否启用：默认 true；函数形式求值并吞掉异常（视作禁用，不崩壳层）。 */
export function isPluginEnabled(plugin: PetPlugin): boolean {
  const flag = plugin.enabled
  if (flag === undefined) return true
  if (typeof flag === 'boolean') return flag
  try {
    return Boolean(flag())
  } catch {
    return false
  }
}

/** 构建注册表：校验 + 排序，返回可直接供菜单使用的启用插件列表。 */
export function buildRegistry(plugins: PetPlugin[]): PetPlugin[] {
  validatePlugins(plugins)
  return sortedPlugins(plugins).filter(isPluginEnabled)
}
