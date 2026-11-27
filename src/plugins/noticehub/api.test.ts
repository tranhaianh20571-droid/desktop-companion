import { afterEach, describe, expect, it, vi } from 'vitest'
import { assertLoopback, normalizeBoard, NoticeHubApiError, fetchBoard, applyAction, deleteSourceTask } from './api'
import { isNative, requestNoticeHub } from '@/shell/ipc'
import type { BoardTask, TaskBoardResponse } from './types'
vi.mock('@/shell/ipc', () => ({ isNative: vi.fn(() => false), requestNoticeHub: vi.fn() }))
afterEach(() => vi.unstubAllGlobals())

describe('本机请求边界', () => {
  it('接受三种回环主机', () => {
    for (const base of ['http://127.0.0.1:8766', 'http://localhost:8766', 'http://[::1]:8766']) expect(() => assertLoopback(base)).not.toThrow()
  })
  it('拒绝外部主机、认证信息、路径、参数和非 http 协议', () => {
    for (const base of ['https://127.0.0.1:8766', 'http://example.com', 'http://192.168.1.10', 'bad', 'http://u:p@localhost', 'http://localhost/path', 'http://localhost?token=secret']) expect(() => assertLoopback(base)).toThrow(NoticeHubApiError)
  })
  it('错误信息不包含地址中的凭据', () => {
    try { assertLoopback('http://u:private-value@localhost') } catch (error) { expect((error as Error).message).not.toContain('private-value') }
  })
})
describe('响应格式验证', () => {
  it('缺少分组补空数组', () => {
    const result = normalizeBoard({ candidates: [], today: [], week: [], later: [], done: [] })
    expect(result.pinned).toEqual([])
  })
  it('非数组分组安全回退', () => {
    const raw = { candidates: null, today: 'x', week: [], later: [], done: [] } as unknown as TaskBoardResponse
    expect(normalizeBoard(raw).today).toEqual([])
  })
  it('保留有效任务', () => {
    const task: BoardTask = { id: 1, task_key: 'k', summary: '报告', status: 'open', action: '' }
    expect(normalizeBoard({ candidates: [task], today: [], week: [], later: [], done: [] }).candidates).toEqual([task])
  })
  it('错误对象不能伪装成空任务列表', () => { expect(() => normalizeBoard({ ok: false } as unknown as TaskBoardResponse)).toThrow(NoticeHubApiError) })
})
describe('任务请求', () => {
  it('动作通过 X-Token 和 action JSON 提交，禁止跟随重定向', async () => {
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ ok: true, status: 'done' })))
    vi.stubGlobal('fetch', fetch)
    await applyAction('http://127.0.0.1:8766', 'test-token', 12, 'done')
    expect(fetch).toHaveBeenCalledWith('http://127.0.0.1:8766/api/tasks/12', expect.objectContaining({ method: 'POST', headers: expect.objectContaining({ 'X-Token': 'test-token' }), body: '{"action":"done"}', redirect: 'error' }))
  })
  it('非明确 ok:true 不能当成写入成功', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('{}')))
    await expect(applyAction('http://localhost', '', 1, 'done')).rejects.toThrow('操作未被确认')
  })
  it('删除只走专用路径和空 JSON；原生端传专用动作而不是旧 delete', async () => {
    const result = { ok: true, cleanup_pending: false }
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify(result)))
    vi.stubGlobal('fetch', fetch)
    await expect(deleteSourceTask('http://localhost', 'test-token', 12)).resolves.toEqual({ cleanup_pending: false })
    expect(fetch).toHaveBeenCalledWith('http://localhost/api/tasks/12/delete-source', expect.objectContaining({ method: 'POST', body: '{}', redirect: 'error' }))
    vi.mocked(isNative).mockReturnValueOnce(true); vi.mocked(requestNoticeHub).mockResolvedValueOnce({ status: 200, body: result })
    await deleteSourceTask('http://localhost', 'test-token', 12)
    expect(requestNoticeHub).toHaveBeenCalledWith('http://localhost', 'test-token', 12, 'delete-source')
    expect(fetch).toHaveBeenCalledTimes(1)
  })
  it('拒绝无效任务编号和不明确的清理回执，不降级到旧删除', async () => {
    const fetch = vi.fn().mockResolvedValue(new Response(JSON.stringify({ ok: true })))
    vi.stubGlobal('fetch', fetch)
    await expect(deleteSourceTask('http://localhost', '', -2)).rejects.toThrow('任务编号无效'); expect(fetch).not.toHaveBeenCalled()
    await expect(deleteSourceTask('http://localhost', '', 3)).rejects.toThrow('删除结果未确认'); expect(fetch).toHaveBeenCalledTimes(1)
  })
  it('只保留媒体展示所需字段，忽略无效引用', () => {
    const valid = { id: 'a'.repeat(64), kind: 'image', state: 'ready' }
    const raw = { today: [{ id: 1, summary: '含图', source_media: [{ ...valid, url: 'private-token' }, null, { ...valid, id: 'x' }, valid] }] } as unknown as TaskBoardResponse
    expect(normalizeBoard(raw).today[0].source_media).toEqual([valid])
  })
  it('401 指明需要重新填写令牌', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('{}', { status: 401 })))
    await expect(fetchBoard('http://localhost', '')).rejects.toMatchObject({ kind: 'auth' })
  })
})
