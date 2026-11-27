// 原生应用经受限 IPC 请求本机服务，浏览器仅用于开发预览。
import { isNative, requestNoticeHub } from '@/shell/ipc'
import type { BoardTask, SourceBlock, TaskAction, TaskActionResponse, TaskBoardResponse } from './types'
export const DEFAULT_API_BASE = 'http://127.0.0.1:8766'
export type ApiErrorKind = 'network' | 'http' | 'json' | 'auth' | 'unsafe-url'
export class NoticeHubApiError extends Error {
  constructor(public kind: ApiErrorKind, message: string, public httpStatus?: number) { super(message); this.name = 'NoticeHubApiError' }
}
export function assertLoopback(base: string): void {
  let url: URL
  try { url = new URL(base) } catch { throw new NoticeHubApiError('unsafe-url', 'API 地址无效，请填写本机服务地址。') }
  if (url.protocol !== 'http:' || !['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname) || url.username || url.password || url.pathname !== '/' || url.search || url.hash) {
    throw new NoticeHubApiError('unsafe-url', '请使用不含账号、路径或参数的本机回环地址。')
  }
}
async function request(base: string, token: string, timeoutMs: number, taskId?: number, action?: TaskAction | 'delete-source'): Promise<unknown> {
  assertLoopback(base)
  let result: { status: number; body: unknown }
  try {
    if (isNative()) result = await requestNoticeHub(base, token, taskId, action)
    else {
      const headers: Record<string, string> = { Accept: 'application/json' }
      if (token.trim()) headers['X-Token'] = token.trim()
      if (action) headers['Content-Type'] = 'application/json'
      const suffix = action === 'delete-source' ? '/delete-source' : ''
      const response = await fetch(`${base.replace(/\/$/, '')}/api/tasks${taskId === undefined ? '' : `/${taskId}`}${suffix}`, {
        method: action ? 'POST' : 'GET', headers, body: action ? JSON.stringify(suffix ? {} : { action }) : undefined,
        signal: AbortSignal.timeout(timeoutMs), redirect: 'error',
      })
      let body: unknown
      try { body = await response.json() } catch { throw new NoticeHubApiError('json', '服务返回格式异常，请检查群务台版本。') }
      result = { status: response.status, body }
    }
  } catch (err) {
    if (err instanceof NoticeHubApiError) throw err
    const detail = err instanceof Error ? err.message : String(err)
    if (detail.includes('找不到群务台的访问令牌')) throw new NoticeHubApiError('auth', '找不到群务台的访问令牌：请确认群务台已安装，或在连接设置里手动填写。')
    throw new NoticeHubApiError('network', '无法连接群务台，请确认群务台已经启动。')
  }
  if (result.status === 401) throw new NoticeHubApiError('auth', '访问令牌不对：群务台可能换过令牌，请在连接设置里清空令牌让它自动读取，或重新填写。', 401)
  if (result.status < 200 || result.status >= 300) throw new NoticeHubApiError('http', `群务台未接受请求（HTTP ${result.status}），请刷新后重试。`, result.status)
  return result.body
}
export async function fetchBoard(base: string, token: string, timeoutMs = 5000): Promise<TaskBoardResponse> {
  return normalizeBoard(await request(base, token, timeoutMs) as TaskBoardResponse)
}
export async function applyAction(base: string, token: string, taskId: number, action: TaskAction, timeoutMs = 5000): Promise<TaskActionResponse> {
  if (!Number.isSafeInteger(taskId) || taskId <= 0) throw new NoticeHubApiError('http', '任务编号无效，请刷新列表。')
  const data = await request(base, token, timeoutMs, taskId, action) as TaskActionResponse
  if (!data || data.ok !== true) throw new NoticeHubApiError('http', '操作未被确认，请刷新后重试。')
  return data
}
export async function deleteSourceTask(base: string, token: string, taskId: number) {
  if (!Number.isSafeInteger(taskId) || taskId <= 0) throw new NoticeHubApiError('http', '任务编号无效，请刷新列表。')
  const data = await request(base, token, 5000, taskId, 'delete-source') as { ok?: unknown; cleanup_pending?: unknown } | null
  if (data?.ok !== true || typeof data.cleanup_pending !== 'boolean') throw new NoticeHubApiError('json', '删除结果未确认，请刷新核对。')
  return { cleanup_pending: data.cleanup_pending }
}
export function normalizeBoard(raw: TaskBoardResponse): TaskBoardResponse {
  if (!raw || typeof raw !== 'object' || !['candidates', 'today', 'week', 'later', 'done'].some((key) => Array.isArray((raw as unknown as Record<string, unknown>)[key]))) {
    throw new NoticeHubApiError('json', '服务未返回待办列表，请检查地址和服务版本。')
  }
  const arr = (value: unknown): BoardTask[] => Array.isArray(value) ? value.filter((task) => task && Number.isSafeInteger(task.id) && typeof task.summary === 'string').map((task: BoardTask) => {
    if (task.source_media === undefined && task.source_blocks === undefined) return task
    const groups = Array.isArray(task.source_blocks) ? task.source_blocks.filter(g => g && typeof g.source_id === 'string' && Array.isArray(g.blocks)).map(g => ({
      source_id: g.source_id,
      blocks: g.blocks.flatMap((b): SourceBlock[] => {
        if (!b) return []
        if (b.type === 'text' && typeof b.text === 'string') return [{ type: 'text', text: b.text }]
        if (b.type === 'card' && typeof b.text === 'string') return [{ type: 'card', text: b.text, url: typeof b.url === 'string' ? b.url : undefined }]
        if (b.type === 'media' && Number.isSafeInteger(b.order) && b.order >= 0) return [{ type: 'media', order: b.order, id: b.id === undefined ? undefined : typeof b.id === 'string' && /^[a-f0-9]{64}$/i.test(b.id) ? b.id : '' }]
        return []
      }),
    })) : []
    const seen = new Set<string>()
    const media = Array.isArray(task.source_media) ? task.source_media.flatMap(item => {
      if (!item || typeof item.id !== 'string' || !/^[a-f0-9]{64}$/i.test(item.id) || seen.has(item.id) || !['image', 'sticker', 'animation'].includes(item.kind)) return []
      seen.add(item.id)
      return [{ id: item.id, kind: item.kind, state: item.state, ...(typeof item.source_id === 'string' ? { source_id: item.source_id } : {}), ...(Number.isSafeInteger(item.order) ? { order: item.order } : {}) }]
    }) : []
    return { ...task, source_media: media, source_blocks: groups }
  }) : []
  return { ...raw, candidates: arr(raw.candidates), today: arr(raw.today), week: arr(raw.week), later: arr(raw.later), done: arr(raw.done), pinned: arr(raw.pinned) }
}
