import { useEffect, useState } from 'react'
import { useI18n } from '../i18n.tsx'
import { CloseIcon } from './Icons.tsx'

export interface ToastItem {
  id: number
  text: string
  tone?: 'info' | 'ok' | 'warn' | 'error'
  actionLabel?: string
  onAction?: () => void | Promise<void>
  durationMs?: number
}

export default function Toast({
  items,
  onDismiss,
}: {
  items: ToastItem[]
  onDismiss: (id: number) => void
}) {
  if (!items.length) return null
  return (
    <div className="toast-stack" aria-live="polite">
      {items.map((item) => (
        <ToastEntry key={item.id} item={item} onDismiss={onDismiss} />
      ))}
    </div>
  )
}

function ToastEntry({
  item,
  onDismiss,
}: {
  item: ToastItem
  onDismiss: (id: number) => void
}) {
  const { t } = useI18n()
  const [busy, setBusy] = useState(false)
  const duration = item.durationMs ?? 8000

  useEffect(() => {
    if (duration <= 0) return
    const timer = setTimeout(() => onDismiss(item.id), duration)
    return () => clearTimeout(timer)
  }, [duration, item.id, onDismiss])

  const trigger = async () => {
    if (!item.onAction || busy) return
    setBusy(true)
    try {
      await item.onAction()
    } finally {
      onDismiss(item.id)
    }
  }

  const tone = item.tone ?? 'info'
  return (
    <div className={`toast toast-${tone}`} role={tone === 'error' ? 'alert' : 'status'}>
      <span className="toast-text">
        {item.text}
        {item.actionLabel && ' · '}
      </span>
      {item.actionLabel && item.onAction && (
        <button className="toast-action" onClick={trigger} disabled={busy}>
          {busy ? '…' : item.actionLabel}
        </button>
      )}
      <button className="toast-close" onClick={() => onDismiss(item.id)} aria-label={t('common.close')}>
        <CloseIcon size={13} />
      </button>
    </div>
  )
}
