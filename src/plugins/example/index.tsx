// 示例插件：最小可运行插件，证明「新增插件不改壳层代码」。
// 它只导出一个 PetPlugin 描述对象，注册到 plugins/index.ts 即可出现在右键菜单和面板。

import type { PetPlugin, PanelProps } from '@/shell/pluginTypes'

function ExamplePanel({ api, pluginId }: PanelProps) {
  const greeting = api.getSetting(pluginId, 'greeting')
  return (
    <div className="example-panel">
      <h2>示例插件面板</h2>
      <p>这是一个最小插件，用来证明新增能力不需要修改桌宠底座。</p>
      <p className="example-panel__setting">
        配置 greeting = <strong>{String(greeting ?? '（未设置）')}</strong>
      </p>
      <div className="example-panel__actions">
        <button type="button" onClick={() => api.notify('示例插件：你好呀！')}>
          发一条通知
        </button>
        <button type="button" onClick={() => void api.closePanel()}>
          关闭面板
        </button>
      </div>
      <pre className="example-panel__hint">
{`新增插件步骤：
1. 建一个目录，导出 PetPlugin 对象
2. 在 src/plugins/index.ts 里导入并加入数组
3. 右键菜单会自动出现，壳层代码无需改动`}
      </pre>
    </div>
  )
}

const examplePlugin: PetPlugin = {
  id: 'example',
  name: '示例插件',
  icon: '🧩',
  menuOrder: 100,
  Panel: ExamplePanel,
  settings: {
    greeting: '你好',
  },
  // 只作为插件协议示例保留在代码里，不出现在右键菜单。
  enabled: false,
  quips: [
    { theme: 'daily', lines: ['插件化真是太方便啦'] },
  ],
}

export default examplePlugin
