import type { ReactNode } from 'react'
import type { BoardTask, SourceMedia } from './types'
import { SourceText } from './SourceText'
import { MediaItem } from './MediaItem'

export function Original({ task, media, canRead, ordered }: { task: BoardTask; media: SourceMedia[]; canRead: boolean; ordered: boolean }) {
  const used = new Set<string>()
  const covered: string[] = []
  const renderMedia = (item: SourceMedia) => {
    if (used.has(item.id)) return null
    used.add(item.id)
    return <MediaItem key={`${task.id}:${item.id}:${item.state}:${canRead}`} taskId={task.id} media={item} index={media.indexOf(item)} canRead={canRead} />
  }
  const groups = new Map<string, ReactNode[]>()
  if (ordered) {
    for (const group of task.source_blocks ?? []) {
      const nodes = groups.get(group.source_id) ?? []
      groups.set(group.source_id, nodes)
      for (const block of group.blocks) {
        const key = `block-${nodes.length}`
        if (block.type === 'media') {
          const item = block.id !== undefined ? media.find(m => m.id === block.id && (!m.source_id || m.source_id === group.source_id))
            : media.find(m => m.source_id === group.source_id && m.order === block.order)
          nodes.push(item ? renderMedia(item) : <p key={key} className="source-media__state">媒体暂不可用</p>)
        } else {
          covered.push(block.text)
          nodes.push(<SourceText key={key} text={block.text} cardUrl={block.type === 'card' ? block.url ?? null : undefined} />)
        }
      }
    }
  }
  const rest: ReactNode[] = []
  for (const item of media) {
    if (used.has(item.id)) continue
    if (item.source_id) {
      const nodes = groups.get(item.source_id) ?? []
      nodes.push(renderMedia(item)); groups.set(item.source_id, nodes)
    } else rest.push(renderMedia(item))
  }
  const squeeze = (s: string) => s.replace(/\s+/g, '')
  const fallback = task.source_text && squeeze(task.source_text) !== squeeze(covered.join(''))
  return <>
    {fallback && <SourceText text={task.source_text!} />}
    {Array.from(groups, ([id, nodes], i) => nodes.some(Boolean) && <section key={id} className="source-group" aria-label={`来源 ${i + 1}`}>
      {groups.size > 1 && <h4>来源 {i + 1}</h4>}{nodes}
    </section>)}
    {rest.length > 0 && <div className="source-media">{rest}</div>}
  </>
}
