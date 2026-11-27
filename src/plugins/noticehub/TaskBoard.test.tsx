// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { TaskBoard } from './TaskBoard'
import { fetchBoard, applyAction, deleteSourceTask } from './api'
import { invoke } from '@tauri-apps/api/core'
import type { BoardTask, TaskBoardResponse } from './types'
vi.mock('./api', () => ({ fetchBoard: vi.fn(), applyAction: vi.fn(), deleteSourceTask: vi.fn(), DEFAULT_API_BASE: 'http://127.0.0.1:8766' }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => true }))
afterEach(() => { cleanup(); vi.resetAllMocks() })
const task = (id: number, status: BoardTask['status']): BoardTask => ({ id, status, summary: `事项${id}`, task_key: `k${id}`, action: '', source: 'wechat', groups: ['课程群'] })
const board = (today: BoardTask[] = [], candidates: BoardTask[] = [], done: BoardTask[] = []): TaskBoardResponse => ({ today, candidates, done, week: [], later: [] })
describe('桌宠轻量待办', () => {
  it('一次只显示选中分组，保留来源并支持切换', async () => {
    vi.mocked(fetchBoard).mockResolvedValue(board([task(1, 'open')], [task(2, 'candidate')]))
    render(<TaskBoard apiBase="http://localhost" token="" />)
    await screen.findByText('事项1')
    expect(screen.queryByText('事项2')).toBeNull()
    expect(screen.getByText('微信')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: /待确认/ }))
    expect(screen.getByText('事项2')).toBeTruthy()
    expect(screen.queryByText('事项1')).toBeNull()
  })
  it('操作失败保留卡片与原状态，不显示完成成功', async () => {
    vi.mocked(fetchBoard).mockResolvedValue(board([task(1, 'open')]))
    vi.mocked(applyAction).mockRejectedValue(new Error('连接中断'))
    render(<TaskBoard apiBase="http://localhost" token="" />)
    await screen.findByText('事项1')
    fireEvent.click(screen.getByRole('button', { name: '标记完成' }))
    expect((await screen.findByRole('alert')).textContent).toContain('任务保持原状态')
    expect(screen.getByText('事项1')).toBeTruthy()
    expect(screen.getByRole('button', { name: '标记完成' })).toBeTruthy()
  })
  it('确认成功后重新拉取，卡片从待确认进入待处理', async () => {
    vi.mocked(fetchBoard).mockResolvedValueOnce(board([], [task(2, 'candidate')])).mockResolvedValue(board([task(2, 'open')]))
    vi.mocked(applyAction).mockResolvedValue({ ok: true, status: 'open' })
    render(<TaskBoard apiBase="http://localhost" token="" />)
    await screen.findByText('暂时没有待处理事项')
    fireEvent.click(screen.getByRole('button', { name: /待确认/ }))
    fireEvent.click(screen.getByRole('button', { name: '确认待办' }))
    await waitFor(() => expect(applyAction).toHaveBeenCalledWith('http://localhost', '', 2, 'confirm'))
    await screen.findByText('没有待确认事项')
    fireEvent.click(screen.getByRole('button', { name: /待处理/ }))
    expect(screen.getByText('事项2')).toBeTruthy()
  })
  it('旧服务和非布尔能力不显示删除或媒体操作', async () => {
    const item = { ...task(1, 'open'), source_media: [{ id: 'a'.repeat(64), kind: 'image' as const, state: 'ready' }] }
    vi.mocked(fetchBoard).mockResolvedValueOnce(board([item])).mockResolvedValueOnce({ ...board([item]), capabilities: { source_media: 'true', delete_source_task: 1 } } as unknown as TaskBoardResponse)
    render(<TaskBoard apiBase="http://localhost" token="" />)
    await screen.findByText('事项1')
    for (let i = 0; i < 2; i++) {
      expect(screen.queryByText('删除待办')).toBeNull(); expect(screen.queryByText('查看原文')).toBeNull()
      if (!i) { fireEvent.click(screen.getByText('刷新')); await waitFor(() => expect((screen.getByText('刷新') as HTMLButtonElement).disabled).toBe(false)) }
    }
    expect(deleteSourceTask).not.toHaveBeenCalled(); expect(invoke).not.toHaveBeenCalled()
  })
  it('先确认或取消；只提交一次，刷新数量且移除卡片后仍提示清理待重试', async () => {
    const capabilities = { delete_source_task: true }
    vi.mocked(fetchBoard).mockResolvedValueOnce({ ...board([task(1, 'open')]), capabilities }).mockResolvedValue({ ...board(), capabilities })
    let finish!: (value: { cleanup_pending: boolean }) => void
    vi.mocked(deleteSourceTask).mockReturnValue(new Promise(resolve => { finish = resolve }))
    render(<TaskBoard apiBase="http://localhost" token="" />)
    fireEvent.click(await screen.findByText('删除待办'))
    expect(screen.getByText(/再次处理原通知/)).toBeTruthy()
    fireEvent.click(screen.getByText('取消')); expect(deleteSourceTask).not.toHaveBeenCalled()
    fireEvent.click(screen.getByText('删除待办')); fireEvent.click(screen.getByText('确认删除'))
    const pending = screen.getByRole('button', { name: '正在删除…' }) as HTMLButtonElement
    expect(pending.disabled).toBe(true); fireEvent.click(pending)
    expect(deleteSourceTask).toHaveBeenCalledTimes(1); expect(deleteSourceTask).toHaveBeenCalledWith('http://localhost', '', 1)
    expect(screen.getByText('事项1')).toBeTruthy()
    finish({ cleanup_pending: true })
    await screen.findByText('待办已删除，部分媒体清理待重试')
    expect(screen.queryByText('事项1')).toBeNull(); expect(screen.getByRole('button', { name: /待处理/ }).textContent).toBe('待处理0')
    expect(fetchBoard).toHaveBeenCalledTimes(2); expect(applyAction).not.toHaveBeenCalled()
  })
  it('删除出错保留卡片且不显示原始错误，可靠来源不提示重现', async () => {
    vi.mocked(fetchBoard).mockResolvedValue({ ...board([{ ...task(1, 'open'), source_identity_reliable: true }]), capabilities: { delete_source_task: true } })
    vi.mocked(deleteSourceTask).mockRejectedValue(new Error('token=private-test'))
    render(<TaskBoard apiBase="http://localhost" token="" />)
    fireEvent.click(await screen.findByText('删除待办')); expect(screen.queryByText(/再次处理原通知/)).toBeNull()
    fireEvent.click(screen.getByText('确认删除')); expect((await screen.findByRole('alert')).textContent).toContain('刷新')
    expect(screen.getByText('事项1')).toBeTruthy(); expect(document.body.textContent).not.toContain('private-test')
  })
  it('不同端口绝不读取默认安装中的同编号媒体', async () => {
    vi.mocked(fetchBoard).mockResolvedValue({ ...board([{ ...task(1, 'open'), source_media: [{ id: 'b'.repeat(64), kind: 'image', state: 'ready' }] }]), capabilities: { source_media: true } })
    render(<TaskBoard apiBase="http://127.0.0.1:9999" token="custom" />)
    fireEvent.click(await screen.findByText('查看原文')); expect(screen.getByText(/当前连接不支持媒体预览/)).toBeTruthy()
    expect(invoke).not.toHaveBeenCalled(); expect(screen.queryByRole('img')).toBeNull()
  })
  it('空任务显示空状态，连接失败显示可恢复错误', async () => {
    vi.mocked(fetchBoard).mockResolvedValue(board())
    const result = render(<TaskBoard apiBase="http://localhost" token="" />)
    await screen.findByText('暂时没有待处理事项')
    expect(result.container.querySelectorAll('article')).toHaveLength(0)
    vi.mocked(fetchBoard).mockRejectedValue(new Error('服务尚未启动'))
    fireEvent.click(screen.getByRole('button', { name: '刷新' }))
    expect((await screen.findByRole('alert')).textContent).toContain('服务尚未启动')
  })
})
