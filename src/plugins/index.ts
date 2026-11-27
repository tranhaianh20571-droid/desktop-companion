// 插件清单（草案 §9.2 #26）：静态导入所有插件并导出数组。
// 第一阶段用静态注册最稳；以后支持外部插件时改成扫描目录，接口不变。
// 新增一个插件只需在这里加一行导入并放进数组，壳层代码不动。

import type { PetPlugin } from '@/shell/pluginTypes'
import examplePlugin from './example'
import noticehubPlugin from './noticehub'

export const plugins: PetPlugin[] = [noticehubPlugin, examplePlugin]
