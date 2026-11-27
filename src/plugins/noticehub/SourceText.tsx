import { useState, type MouseEvent, type ReactNode } from 'react'
import { openSourceUrl } from '../../shell/ipc'

// 中文句读是正文边界；ASCII 括号和方括号可能属于路径或 IPv6 地址。
const boundary = /[\s<>"'`“”‘’。，、；：！？（）《》〈〉【】「」『』…]/u
function* sourceLinks(text: string) {
  const scheme = /(?<![\w+./:@%-])https?:\/\//gi
  for (let match = scheme.exec(text); match; match = scheme.exec(text)) {
    const start = match.index
    const authority = scheme.lastIndex
    const closers: string[] = []
    let end = authority
    for (; end < text.length; end++) {
      const ch = text[end]
      if (boundary.test(ch)) break
      if (ch === '(' || ch === '[' || ch === '{') closers.push(ch === '(' ? ')' : ch === '[' ? ']' : '}')
      else if (ch === ')' || ch === ']' || ch === '}') {
        if (closers.pop() !== ch) break
      }
    }
    scheme.lastIndex = end
    const url = text.slice(start, end).replace(/[.,;:!?]+$/, '')
    // URL 会自动修复缺失主机的斜杠、反斜杠等输入；不把修复结果当作原文链接。
    if (!url.slice(match[0].length) || /[/#?]/.test(text[authority]) || /[\\\x00-\x1f\x7f]/.test(url)) continue
    try { new URL(url) } catch { continue }
    yield { start, url }
  }
}

export function SourceText({ text, cardUrl }: { text: string; cardUrl?: string | null }) {
  const [failedUrl, setFailedUrl] = useState('')
  async function open(url: string) {
    setFailedUrl('')
    try { await openSourceUrl(url) } catch { setFailedUrl(url) }
  }
  function click(event: MouseEvent, url: string) {
    event.preventDefault()
    if (event.button === 0 || event.button === 1) void open(url)
  }

  function link(key: number, url: string, label: string) {
    return <span key={key} role="link" tabIndex={0}
      onClick={event => click(event, url)} onAuxClick={event => click(event, url)}
      onKeyDown={event => {
        if (event.key === 'Enter') { event.preventDefault(); if (!event.repeat) void open(url) }
      }}>{label}</span>
  }
  const parts: ReactNode[] = []
  if (cardUrl !== undefined) {
    // A card title is not itself a target; only an explicit complete HTTP(S) URL is.
    let valid = false
    if (cardUrl && /^https?:\/\/[^\s/?#\\]/i.test(cardUrl) && !/[\s\\\x00-\x1f\x7f]/.test(cardUrl)) {
      try { const u = new URL(cardUrl); valid = !u.username && !u.password } catch { /* Plain title. */ }
    }
    parts.push(valid && cardUrl ? link(0, cardUrl, text || '打开网页') : text)
  } else {
    let cursor = 0
    for (const { start, url } of sourceLinks(text)) {
      parts.push(text.slice(cursor, start), link(start, url, url)); cursor = start + url.length
    }
    parts.push(text.slice(cursor))
  }
  return <>
    <p className="task-card__source-text">{parts}</p>
    {failedUrl && <p className="board-error" role="alert">{cardUrl !== undefined ? '无法打开此网页，请稍后重试。' : `无法打开链接，可复制到浏览器：${failedUrl}`}</p>}
  </>
}
