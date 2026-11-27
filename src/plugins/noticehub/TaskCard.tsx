import { useState } from 'react'
import type { BoardTask, TaskAction } from './types'
import { Original } from './Original'
import { SOURCE_LABELS } from './types'

interface Props {
  task: BoardTask
  bucketLabel?: string
  pending?: boolean
  showMedia?: boolean
  canReadMedia?: boolean
  deleting?: boolean
  onDelete?: (task: BoardTask) => void
  onAction?: (task: BoardTask, action: TaskAction) => void
}
export function TaskCard({ task, bucketLabel, pending, onAction, showMedia, canReadMedia = false, deleting, onDelete }: Props) {
  const [expanded, setExpanded] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const media = showMedia ? task.source_media ?? [] : []
  const primary = task.status === 'candidate' ? 'confirm' : task.status === 'done' ? 'reopen' : 'done'
  const label = primary === 'confirm' ? '确认待办' : primary === 'reopen' ? '恢复待办' : '标记完成'
  return (
    <article className={`task-card${task.overdue ? ' task-card--overdue' : ''}`} aria-label={task.summary}>
      <div className="task-card__top">
        <span className="task-card__source">{SOURCE_LABELS[task.source ?? ''] ?? task.source ?? '其他来源'}</span>
        {bucketLabel && <span>{bucketLabel}</span>}
        {task.overdue && <span className="task-card__overdue">已逾期</span>}
      </div>
      <h3 className="task-card__title">{task.summary}</h3>
      {task.groups?.length ? <p className="task-card__groups">{task.groups.join(' · ')}</p> : null}
      {(task.deadline_text || task.deadline) && <p className="task-card__deadline">{task.deadline_text || task.deadline}</p>}
      {task.status === 'candidate' && task.confidence_reason && <p className="task-card__confidence">{task.confidence_reason}</p>}
      {expanded && <Original task={task} media={media} canRead={canReadMedia} ordered={showMedia === true} />}
      {onDelete && confirming ? <div className="task-card__confirm" role="group" aria-label="删除待办确认">
        <p>删除这条待办并清理仅供它使用的本地媒体？不会删除群聊中的原消息。</p>
        {task.source_identity_reliable !== true && <p>来源无法可靠识别，再次处理原通知时，这条待办可能重现。</p>}
        <div className="task-card__actions"><button type="button" autoFocus disabled={pending} onClick={() => setConfirming(false)}>取消</button>
          <button className="task-card__delete" type="button" disabled={pending} onClick={() => { setExpanded(false); onDelete(task) }}>{deleting ? '正在删除…' : '确认删除'}</button></div>
      </div> : <div className="task-card__actions">
        {onDelete && <button className="task-card__delete" type="button" disabled={pending} onClick={() => setConfirming(true)}>删除待办</button>}
        {(Boolean(task.source_text) || media.length > 0 || (showMedia && task.source_blocks?.some(g => g.blocks.length))) && <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>{expanded ? '收起原文' : '查看原文'}</button>}
        {onAction && <button className="task-card__primary" type="button" disabled={pending} onClick={() => onAction(task, primary)}>{pending && !deleting ? '处理中…' : label}</button>}
      </div>}
    </article>
  )
}
