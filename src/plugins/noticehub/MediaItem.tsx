import { useEffect, useRef, useState } from 'react'
import { readTaskMedia } from '@/shell/ipc'
import type { SourceMedia } from './types'

const labels = { image: '图片', sticker: '表情', animation: '动图' }

function FullImage({ src, label, close }: { src: string; label: string; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [actualSize, setActualSize] = useState(false)
  useEffect(() => {
    const el = dialog.current!
    el.showModal()
    return () => el.close()
  }, [])
  return <dialog ref={dialog} className="media-viewer" aria-label={`${label}大图`}
    onCancel={e => { e.preventDefault(); close() }}
    onKeyDown={e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close() } }}>
    <div className="media-viewer__tools"><button type="button" onClick={() => setActualSize(!actualSize)}>{actualSize ? '适应窗口' : '原始尺寸'}</button>
      <button type="button" autoFocus onClick={close}>关闭大图</button></div>
    <div className="media-viewer__canvas"><img className={actualSize ? 'actual-size' : ''} src={src} alt={label} draggable={false} /></div>
  </dialog>
}

/** Only mounted inside expanded originals. Nothing here survives closing the card. */
export function MediaItem({ taskId, media, index, canRead }: { taskId: number; media: SourceMedia; index: number; canRead: boolean }) {
  const [src, setSrc] = useState('')
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [full, setFull] = useState(false)
  const label = `${labels[media.kind]} ${index + 1}`
  useEffect(() => {
    if (!canRead || media.state !== 'ready') return
    let active = true
    // StrictMode can unmount and immediately remount the reader; skip disposed work.
    void Promise.resolve().then(async () => {
      if (!active) return
      try { const value = await readTaskMedia(taskId, media.id); if (active) setSrc(value) }
      catch { if (active) setFailed(true) }
    })
    return () => { active = false }
  }, [taskId, media.id, media.state, canRead, attempt])
  if (media.state !== 'ready') return <p className="source-media__state">{label}：媒体暂不可用</p>
  if (!canRead) return <p className="source-media__state">{label}：当前连接不支持媒体预览</p>
  if (failed) return <p className="source-media__state" role="alert">{label}：读取失败。<button type="button" onClick={() => { setSrc(''); setFailed(false); setAttempt(n => n + 1) }}>重试</button></p>
  if (!src) return <p className="source-media__state" role="status">正在读取{label}…</p>
  return <>
    <button className="source-media__preview" type="button" aria-label={`查看${label}大图`} onClick={() => setFull(true)}>
      <img src={src} alt={label} draggable={false} onError={() => { setSrc(''); setFailed(true); setFull(false) }} />
      <span>{label} · 查看大图</span>
    </button>
    {full && <FullImage src={src} label={label} close={() => setFull(false)} />}
  </>
}
