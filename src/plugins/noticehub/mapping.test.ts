import { describe, expect, it } from 'vitest'
import type { BoardTask } from './types'
import { columnOf, resolveMove, toColumns } from './mapping'

function task(id: number, status: BoardTask['status']): BoardTask {
  return { id, task_key: `manual:${id}`, summary: `任务${id}`, status, action: '' }
}

describe('任务状态 → 看板列（草案 §7.3：视图分组不是状态）', () => {
  it('done 状态归 done 列', () => {
    expect(columnOf(task(1, 'done'))).toBe('done')
  })
  it('candidate 状态归 candidates 列', () => {
    expect(columnOf(task(1, 'candidate'))).toBe('candidates')
  })
  it('open 状态归 open 列', () => {
    expect(columnOf(task(1, 'open'))).toBe('open')
  })
})

describe('拖拽列 → action 映射（关键：不能写坏状态）', () => {
  it('候选 → 待处理 = confirm', () => {
    const r = resolveMove(task(1, 'candidate'), 'open')
    expect(r).toMatchObject({ kind: 'action', action: 'confirm' })
  })

  it('候选 → 已完成 = done', () => {
    expect(resolveMove(task(1, 'candidate'), 'done')).toMatchObject({ kind: 'action', action: 'done' })
  })

  it('待处理 → 已完成 = done', () => {
    expect(resolveMove(task(1, 'open'), 'done')).toMatchObject({ kind: 'action', action: 'done' })
  })

  it('已完成 → 待处理 = reopen', () => {
    expect(resolveMove(task(1, 'done'), 'open')).toMatchObject({ kind: 'action', action: 'reopen' })
  })

  it('禁止手工拖入候选列（候选只能系统产生）', () => {
    expect(resolveMove(task(1, 'open'), 'candidates')).toMatchObject({ kind: 'forbidden' })
    expect(resolveMove(task(1, 'done'), 'candidates')).toMatchObject({ kind: 'forbidden' })
  })

  it('拖到同一列是无操作', () => {
    expect(resolveMove(task(1, 'done'), 'done')).toMatchObject({ kind: 'noop' })
    expect(resolveMove(task(1, 'open'), 'open')).toMatchObject({ kind: 'noop' })
    expect(resolveMove(task(1, 'candidate'), 'candidates')).toMatchObject({ kind: 'noop' })
  })

  it('不产生 delete/dismiss/snooze 这类非拖列动作', () => {
    const actions = [
      resolveMove(task(1, 'candidate'), 'open'),
      resolveMove(task(1, 'candidate'), 'done'),
      resolveMove(task(1, 'open'), 'done'),
      resolveMove(task(1, 'done'), 'open'),
    ].map((r) => (r.kind === 'action' ? r.action : null))
    expect(actions).toEqual(['confirm', 'done', 'done', 'reopen'])
  })
})

describe('toColumns：today/week/later 合并进待处理列', () => {
  it('按 today/week/later 合并并带原分组标签', () => {
    const board = {
      candidates: [task(1, 'candidate')],
      today: [task(2, 'open')],
      week: [task(3, 'open')],
      later: [task(4, 'open')],
      done: [task(5, 'done')],
    }
    const cols = toColumns(board)
    expect(cols.candidates.map((t) => t.id)).toEqual([1])
    expect(cols.open.map((o) => [o.task.id, o.bucket])).toEqual([
      [2, 'today'], [3, 'week'], [4, 'later'],
    ])
    expect(cols.done.map((t) => t.id)).toEqual([5])
  })

  it('空响应产生三列空数组（空状态，不造数据）', () => {
    const cols = toColumns({ candidates: [], today: [], week: [], later: [], done: [] })
    expect(cols.candidates).toHaveLength(0)
    expect(cols.open).toHaveLength(0)
    expect(cols.done).toHaveLength(0)
  })
})
