// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { StrictMode } from 'react'
import { TaskCard } from './TaskCard'
import type { BoardTask } from './types'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => true }))
afterEach(() => { cleanup(); vi.resetAllMocks() })

function expand(text: string) {
  const task: BoardTask = { id: 1, task_key: 'k1', status: 'open', summary: '通知', action: '', source_text: text }
  render(<TaskCard task={task} />)
  expect(screen.queryByRole('link')).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: '查看原文' }))
  return screen.getByRole('article').querySelector<HTMLElement>('.task-card__source-text')!
}

// jsdom does not implement HTMLDialogElement's top-layer methods.
if (!HTMLDialogElement.prototype.showModal) {
  HTMLDialogElement.prototype.showModal = function () { this.open = true }
  HTMLDialogElement.prototype.close = function () { this.open = false }
}
const fixtureId = 'a'.repeat(64)
const dataUrl = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw=='
function renderMedia(state = 'ready') {
  const task: BoardTask = { id: 7, task_key: 'k', summary: '图', status: 'open', action: '', source_media: [{ id: fixtureId, kind: 'animation', state }] }
  return render(<TaskCard task={task} showMedia canReadMedia />)
}
describe('原文媒体', () => {
  it('纯媒体原文按需读取；折叠丢弃迟到结果，再次展开重新读取', async () => {
    let finish!: (src: string) => void
    vi.mocked(invoke).mockImplementationOnce(() => new Promise(resolve => { finish = resolve })).mockResolvedValueOnce(dataUrl)
    const view = renderMedia()
    expect(invoke).not.toHaveBeenCalled(); fireEvent.click(screen.getByText('查看原文'))
    expect(screen.getByRole('status').textContent).toContain('正在读取动图'); await act(async () => {}); expect(invoke).toHaveBeenCalledWith('read_task_media', { taskId: 7, mediaId: fixtureId })
    fireEvent.click(screen.getByText('收起原文')); await act(async () => finish(dataUrl))
    expect(screen.queryByRole('img')).toBeNull(); fireEvent.click(screen.getByText('查看原文'))
    expect((await screen.findByRole('img')).getAttribute('src')).toBe(dataUrl); expect(invoke).toHaveBeenCalledTimes(2)
    fireEvent.click(screen.getByRole('button', { name: /查看动图 1大图/ }))
    expect(screen.getByRole('dialog').querySelector('img')?.src).toBe(dataUrl)
    fireEvent.click(screen.getByText('原始尺寸')); expect(screen.getByText('适应窗口')).toBeTruthy()
    fireEvent.keyDown(screen.getByText('关闭大图'), { key: 'Escape' }); expect(screen.queryByRole('dialog')).toBeNull()
    view.unmount(); expect(document.querySelector('img')).toBeNull()
  })
  it('按来源和块顺序展示，跨组同序不误配；卡片标题不是网址，不重复读取', async () => {
    const task: BoardTask = { id: 1, task_key: 'k', summary: '消息', status: 'open', action: '', source_text: '旧记录补充', source_media: [
      { id: fixtureId, source_id: 'first', order: 0, kind: 'image', state: 'ready' },
      { id: 'b'.repeat(64), source_id: 'third', order: 0, kind: 'sticker', state: 'missing' },
    ], source_blocks: [
      { source_id: 'first', blocks: [{ type: 'text', text: '图片在下方' }, { type: 'media', order: 0 }, { type: 'card', text: '报名', url: 'https://example.test/form' }, { type: 'media', order: 0, id: fixtureId }] },
      { source_id: 'second', blocks: [{ type: 'media', order: 0 }, { type: 'card', text: '无链接标题', url: 'javascript:void(0)' }, { type: 'card', text: 'https://title.test' }] },
    ] }
    vi.mocked(invoke).mockResolvedValue(dataUrl)
    render(<StrictMode><TaskCard task={task} showMedia canReadMedia /></StrictMode>)
    fireEvent.click(screen.getByText('查看原文')); await screen.findByRole('img')
    const first = screen.getByRole('region', { name: '来源 1' })
    expect([...first.children].map(n => n.textContent)).toEqual(['来源 1', '图片在下方', '图片 1 · 查看大图', '报名'])
    expect(within(screen.getByRole('region', { name: '来源 2' })).getByText('媒体暂不可用')).toBeTruthy()
    expect(within(screen.getByRole('region', { name: '来源 3' })).getByText(/表情 2/)).toBeTruthy()
    expect(screen.getByText('旧记录补充')).toBeTruthy(); expect(screen.getAllByRole('link')).toHaveLength(1)
    expect(invoke).toHaveBeenCalledTimes(1); fireEvent.click(screen.getByRole('link', { name: '报名' }))
    expect(invoke).toHaveBeenLastCalledWith('open_source_url', { url: 'https://example.test/form' })
  })
  it('不可用的媒体显示占位，不读取字节', () => {
    renderMedia('missing'); fireEvent.click(screen.getByText('查看原文'))
    expect(screen.getByText(/媒体暂不可用/)).toBeTruthy(); expect(invoke).not.toHaveBeenCalled()
  })
  it.each(['https://example.test/?token=test-secret', 'data:image/svg+xml;base64,PHN2Zz4=', 'file:///test-secret'])('拒绝非光栅返回，错误可重试且不显示私密来源', async value => {
    vi.mocked(invoke).mockResolvedValueOnce(value).mockRejectedValueOnce('token=test-secret').mockResolvedValueOnce(dataUrl)
    renderMedia(); fireEvent.click(screen.getByText('查看原文')); await screen.findByRole('alert')
    expect(screen.queryByRole('img')).toBeNull(); expect(document.body.innerHTML).not.toContain(value)
    fireEvent.click(screen.getByText('重试')); await screen.findByRole('alert'); expect(document.body.innerHTML).not.toContain('test-secret')
    fireEvent.click(screen.getByText('重试')); const img = await screen.findByRole('img'); fireEvent.error(img)
    expect(screen.getByRole('alert').textContent).toContain('读取失败')
  })
})

describe('卡片展开的原文链接', () => {
  it('只切分网址；多链接、句读、空白、嵌套括号、IPv6 和字面 HTML 全部原样保留', () => {
    const urls = ['HTTPS://example.org/词条_(A(B))?a=1&b=2#段', 'http://[::1]:8080/path', 'https://example.net/x']
    const text = `  查看（${urls[0]}），备选：${urls[1]}。\r\n\n\t(${urls[2]}).  <img src=x> 《通知标题》`
    const source = expand(text)
    expect(source.textContent).toBe(text)
    expect(within(source).getAllByRole('link').map(el => el.textContent)).toEqual(urls)
    expect(source.querySelector('img')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: '收起原文' }))
    expect(screen.queryByRole('link')).toBeNull()
  })

  it('标题、裸域名、非法协议、没有主机或端口错误的 URL 都不是链接', () => {
    const text = '【报名入口】\n[查看通知]() www.example.org mailto:a@b.test ftp://x.test file:///foo javascript:https://x.test data:text/plain,abc xhttps://x.test https:///oops https://?q=x http://bad:99999 https://'
    const source = expand(text)
    expect(source.textContent).toBe(text)
    expect(screen.queryByRole('link')).toBeNull()
    expect(invoke).not.toHaveBeenCalled()
  })

  it('主键、修饰点击和中键每次只调用对应 URL；右键不打开', () => {
    const urls = ['http://a.test', 'https://b.test/路径?q=1&n=2']
    expand(urls.join('；'))
    const [first, second] = screen.getAllByRole('link')
    expect(document.querySelector('[href]')).toBeNull()
    for (const [type, button, link, ctrlKey] of [
      ['click', 0, first, false], ['click', 0, second, true], ['auxclick', 1, second, false], ['auxclick', 2, first, false],
    ] as const) {
      const event = new MouseEvent(type, { bubbles: true, cancelable: true, button, ctrlKey })
      fireEvent(link, event)
      expect(event.defaultPrevented).toBe(true)
    }
    expect(vi.mocked(invoke).mock.calls).toEqual([urls[0], urls[1], urls[1]].map(url => ['open_source_url', { url }]))
  })

  it('键盘可打开；失败提示可见，原文能选中复制，重试成功后清除提示', async () => {
    const url = 'https://example.org/报名'
    const text = `原文：${url}。\n下一行`
    vi.mocked(invoke).mockRejectedValueOnce('打开失败').mockResolvedValueOnce(undefined)
    const source = expand(text)
    const link = screen.getByRole('link', { name: url })
    link.focus()
    expect(document.activeElement).toBe(link)
    fireEvent.keyDown(link, { key: 'Enter' })
    expect((await screen.findByRole('alert')).textContent).toContain(url)
    const selection = window.getSelection()!
    selection.selectAllChildren(source)
    expect(selection.toString()).toBe(text)
    selection.removeAllRanges()
    fireEvent.click(link)
    expect(screen.queryByRole('alert')).toBeNull()
    expect(vi.mocked(invoke).mock.calls).toEqual(Array(2).fill(['open_source_url', { url }]))
  })
})
