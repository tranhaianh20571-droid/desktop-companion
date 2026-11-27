// 群务台任务数据契约。严格区分「任务状态」与「视图分组」（草案 §7.3）。
// 字段按 notice-hub v1.1.0 真实 API 核对：GET /api/tasks、POST /api/tasks/<id>。
// 来源：noticehub/application/tasks.py、infrastructure/sqlite/store.py、tests/。

/** 后端真实任务状态（唯一事实）。视图分组不是状态。 */
export type TaskStatus = 'candidate' | 'open' | 'done' | 'dismissed' | 'expired'

/** GET /api/tasks 的视图分组字段。today/week/later 都是 status=open，只是按截止时间分桶。 */
export type BoardBucket = 'candidates' | 'today' | 'week' | 'later' | 'done'

/** POST /api/tasks/<id> 的合法 action（服务端 _TASK_ACTIONS + correct 分支）。 */
export type TaskAction =
  | 'confirm'
  | 'dismiss'
  | 'done'
  | 'reopen'
  | 'snooze'
  | 'delete'

export interface SourceMedia {
  id: string
  kind: 'image' | 'sticker' | 'animation'
  state: string
  source_id?: string
  order?: number
}
export type SourceBlock = { type: 'text'; text: string } | { type: 'media'; order: number; id?: string } | { type: 'card'; text: string; url?: string }
export interface SourceGroup { source_id: string; blocks: SourceBlock[] }

/** 任务对象。pinned[] 缺派生字段，故派生字段全部可选，消费方须防御。 */
export interface BoardTask {
  id: number
  task_key: string
  summary: string
  /** AI 提取的建议动作文本，不是 POST 的 action 名。 */
  action: string
  audience?: string
  /** 注意：DB 列 condition_text 在响应中改名为 condition。 */
  condition?: string
  details?: string[]
  category?: 'urgent' | 'action' | 'academic' | 'info' | string
  importance?: number
  deadline?: string
  groups?: string[]
  sender?: string
  evidence?: string
  status: TaskStatus
  digest_id?: number
  confidence?: number
  source?: string
  created_at?: string
  updated_at?: string
  done_at?: string
  confirmed_at?: string
  dismissed_at?: string
  last_reminded_at?: string
  snooze_until?: string
  remind_count?: number
  duplicate_of?: number
  urgent_override?: number | null
  pinned?: boolean
  candidate_detail?: string
  /** 原文，手动任务为 null。没有 content 字段。 */
  source_text?: string | null
  source_media?: SourceMedia[]
  source_blocks?: SourceGroup[]
  source_identity_reliable?: boolean
  duplicate_summary?: string
  done?: boolean

  // —— 仅 bucket 元素（非 pinned）由服务端附加的派生字段，全部可选以兼容 pinned ——
  effective_urgent?: boolean
  deadline_text?: string
  overdue?: boolean
  snoozed?: boolean
  snooze_text?: string
  confidence_text?: string
  confidence_reason?: string
}

export interface BoardStats {
  total: number
  candidate: number
  open: number
  done: number
  dismissed: number
  expired: number
  overdue: number
}

/** GET /api/tasks 响应。没有 ok 字段。 */
export interface TaskBoardResponse {
  capabilities?: { source_media?: boolean; delete_source_task?: boolean }
  headline?: string
  subline?: string
  progress?: number
  stats?: BoardStats
  candidates: BoardTask[]
  today: BoardTask[]
  week: BoardTask[]
  later: BoardTask[]
  done: BoardTask[]
  pinned?: BoardTask[]
}

/** POST /api/tasks/<id> 响应。 */
export interface TaskActionResponse {
  ok: boolean
  id?: number
  action?: string
  done?: boolean
  status?: TaskStatus | ''
  error?: string
}

/** 看板三列（草案 §7.3：today/week/later 作为「待处理」列内的标签，不作拖拽目标）。 */
export type BoardColumn = 'candidates' | 'open' | 'done'

export const COLUMN_LABELS: Record<BoardColumn, string> = {
  candidates: '待确认',
  open: '待处理',
  done: '已完成',
}

/** 来源平台显示名。真实 source 取值见调研。 */
export const SOURCE_LABELS: Record<string, string> = {
  wechat: '微信',
  qq_message: 'QQ',
  onebot: 'QQ',
  qqbot: 'QQ',
  dingtalk: '钉钉',
  chaoxing: '学习通',
  manual: '手动',
  inbox: '收件箱',
}
