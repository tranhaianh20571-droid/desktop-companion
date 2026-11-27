// 紧凑待办：状态切换 + 单列卡片。只在服务端确认成功后更新列表。
import { useCallback, useEffect, useRef, useState } from 'react'
import { fetchBoard, applyAction, deleteSourceTask, DEFAULT_API_BASE } from './api'
import { toColumns } from './mapping'
import type { BoardColumn, BoardTask, TaskAction, TaskBoardResponse } from './types'
import { TaskCard } from './TaskCard'

interface Props { apiBase: string; token: string; refreshMs?: number }
const EMPTY_BOARD: TaskBoardResponse = { candidates: [], today: [], week: [], later: [], done: [] }
const FILTERS: Array<{ id: BoardColumn; label: string }> = [
  { id: 'open', label: '待处理' }, { id: 'candidates', label: '待确认' }, { id: 'done', label: '已完成' },
]
const BUCKET_LABELS = { today: '今天', week: '本周', later: '以后' }

export function TaskBoard(props: Props) {
  // Instance-local task IDs may collide. Drop all card state before changing servers.
  return <ConnectedBoard key={props.apiBase} {...props} />
}
function ConnectedBoard({ apiBase, token, refreshMs = 20000 }: Props) {
  const [board, setBoard] = useState<TaskBoardResponse>(EMPTY_BOARD)
  const [filter, setFilter] = useState<BoardColumn>('open')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [loading, setLoading] = useState(true)
  const [lastSync, setLastSync] = useState('')
  const [pending, setPending] = useState<number | null>(null)
  const [deleting, setDeleting] = useState<number | null>(null)
  const request = useRef(0)
  const busy = useRef(false)
  const alive = useRef(true)

  const load = useCallback(async () => {
    const generation = ++request.current
    setLoading(true)
    try {
      const data = await fetchBoard(apiBase, token)
      if (!alive.current || generation !== request.current) return
      setBoard(data); setError('')
      setLastSync(new Date().toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' }))
    } catch (err) {
      if (alive.current && generation === request.current) setError(err instanceof Error ? err.message : '无法读取待办，请重试。')
    } finally {
      if (alive.current && generation === request.current) setLoading(false)
    }
  }, [apiBase, token])
  useEffect(() => {
    alive.current = true
    setBoard(EMPTY_BOARD); setLastSync(''); setNotice('')
    void load()
    const timer = setInterval(() => { if (!busy.current) void load() }, Math.max(2000, refreshMs))
    return () => { alive.current = false; request.current++; clearInterval(timer) }
  }, [load, refreshMs])

  const act = async (task: BoardTask, action: TaskAction | 'delete-source') => {
    if (busy.current || (action === 'delete-source' && board.capabilities?.delete_source_task !== true)) return
    busy.current = true; request.current++
    setPending(task.id); setError(''); setNotice('')
    try {
      if (action === 'delete-source') {
        setDeleting(task.id)
        const result = await deleteSourceTask(apiBase, token, task.id)
        if (!alive.current) return
        // Acknowledged deletion is final even if the following refresh fails.
        setBoard(prev => {
          const without = (tasks: BoardTask[]) => tasks.filter(t => t.id !== task.id)
          return { ...prev, candidates: without(prev.candidates), today: without(prev.today), week: without(prev.week), later: without(prev.later), done: without(prev.done), pinned: without(prev.pinned ?? []) }
        })
        setNotice(result.cleanup_pending ? '待办已删除，部分媒体清理待重试' : '待办已删除')
      } else {
        await applyAction(apiBase, token, task.id, action)
        if (!alive.current) return
        setNotice(action === 'done' ? '已完成' : action === 'confirm' ? '已加入待处理' : '已恢复待办')
      }
      await load()
    } catch (err) {
      if (alive.current) setError(action === 'delete-source' ? '未能确认删除结果，请刷新列表核对后再试。' : `${err instanceof Error ? err.message : '操作未完成'}。任务保持原状态，请重试。`)
    } finally {
      busy.current = false
      if (alive.current) { setPending(null); setDeleting(null); setLoading(false) }
    }
  }
  const columns = toColumns(board)
  const counts = { open: columns.open.length, candidates: columns.candidates.length, done: columns.done.length }
  const rows = filter === 'open' ? columns.open.map(({ task, bucket }) => ({ task, label: BUCKET_LABELS[bucket] }))
    : columns[filter].map((task) => ({ task, label: undefined }))
  return (
    <div className="noticehub-board">
      <nav className="task-filters" aria-label="待办状态">
        {FILTERS.map(({ id, label }) => <button key={id} type="button" aria-pressed={filter === id} onClick={() => setFilter(id)}>{label}<span>{counts[id]}</span></button>)}
      </nav>
      <div className="task-sync">
        <span>{loading ? '正在同步…' : lastSync ? `${lastSync} 同步` : '尚未同步'}</span>
        <button type="button" disabled={loading || pending !== null} onClick={() => { void load() }}>刷新</button>
      </div>
      {error && <p className="board-error" role="alert">{error}</p>}
      {notice && <p className="action-notice" role="status">{notice}</p>}
      {!loading && rows.length === 0 && !error && <div className="board-empty"><p>{filter === 'open' ? '暂时没有待处理事项' : filter === 'candidates' ? '没有待确认事项' : '还没有已完成事项'}</p><span>{filter === 'open' ? '新待办整理好后会出现在这里。' : filter === 'candidates' ? '需要确认的通知会放在这里。' : '完成一件事，就少一份惦记。'}</span></div>}
      {loading && !lastSync && <p className="loading-state" role="status">正在读取群务台待办…</p>}
      <div className="task-list">{rows.map(({ task, label }) => <TaskCard key={task.id} task={task} bucketLabel={label} pending={pending !== null}
        showMedia={board.capabilities?.source_media === true} canReadMedia={apiBase.replace(/\/$/, '') === DEFAULT_API_BASE}
        deleting={deleting === task.id} onDelete={board.capabilities?.delete_source_task === true ? item => { void act(item, 'delete-source') } : undefined}
        onAction={(item, action) => { void act(item, action) }} />)}</div>
    </div>
  )
}
