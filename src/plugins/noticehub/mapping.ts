// 拖拽列 → POST action 的映射。草案 §7.3 的关键约束：视图分组不是任务状态，
// 只能按真实状态机写合法 action，绝不把 today/week/later 当状态写回。

import type { BoardColumn, BoardTask, TaskAction } from './types'

export type MoveResult =
  | { kind: 'noop'; reason: string }
  | { kind: 'action'; action: TaskAction; reason: string }
  | { kind: 'forbidden'; reason: string }

/**
 * 计算把任务从源列拖到目标列应执行的动作。
 * 三列是 candidates / open / done 的业务状态视图；today/week/later 同属 open。
 *
 * 状态机（来自 noticehub/application/tasks.py）：
 *  - confirm: candidate|open -> open
 *  - done:    candidate|open -> done
 *  - reopen:  done|dismissed|expired -> open
 *  - 候选只能由系统产生，禁止手工把任务拖回 candidates。
 */
export function resolveMove(task: BoardTask, target: BoardColumn): MoveResult {
  const source = columnOf(task)

  if (source === target) {
    return { kind: 'noop', reason: '目标列与当前列相同' }
  }

  if (target === 'candidates') {
    return { kind: 'forbidden', reason: '候选只能由系统产生，不能手工拖入' }
  }

  if (target === 'done') {
    // done 允许来自 candidate / open；来源已是 done 被上面的 noop 拦住。
    return { kind: 'action', action: 'done', reason: '标记为已完成' }
  }

  // target === 'open'
  if (source === 'done') {
    return { kind: 'action', action: 'reopen', reason: '重新打开为待处理' }
  }
  if (source === 'candidates') {
    return { kind: 'action', action: 'confirm', reason: '确认候选为待处理' }
  }
  return { kind: 'forbidden', reason: `无法从 ${source} 移到 open` }
}

/** 任务当前所在的看板列。done 看状态；candidate 看状态；open 统一归 open 列。 */
export function columnOf(task: BoardTask): BoardColumn {
  if (task.status === 'done') return 'done'
  if (task.status === 'candidate') return 'candidates'
  // open / dismissed / expired 中，只有 open 会出现在 bucket 里；
  // dismissed/expired 本就不在视图中，防御性归到 open 避免遗漏。
  return 'open'
}

/** 把 GET 响应的 bucket 聚合成三列。today/week/later 合并进 open，并保留原分组标签。 */
export interface OpenTask {
  task: BoardTask
  bucket: 'today' | 'week' | 'later'
}

export function toColumns(board: {
  candidates: BoardTask[]
  today: BoardTask[]
  week: BoardTask[]
  later: BoardTask[]
  done: BoardTask[]
}): { candidates: BoardTask[]; open: OpenTask[]; done: BoardTask[] } {
  const open: OpenTask[] = [
    ...board.today.map((task) => ({ task, bucket: 'today' as const })),
    ...board.week.map((task) => ({ task, bucket: 'week' as const })),
    ...board.later.map((task) => ({ task, bucket: 'later' as const })),
  ]
  return {
    candidates: board.candidates,
    open,
    done: board.done,
  }
}
