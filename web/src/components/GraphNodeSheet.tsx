// Knoten-Detailkarte (Desktop) bzw. kompaktes Bottom-Sheet (< 700 px) für GraphView & CodeGraphView.
import { useRef, useState, type ReactNode } from 'react'
import { CloseIcon } from './Icons.tsx'
import { useI18n } from '../i18n.tsx'

const SWIPE_THRESHOLD_PX = 28
const SWIPE_CLOSE_PX = 90

export default function GraphNodeSheet({
  nodeKey,
  kindClass,
  kindLabel,
  title,
  metaLine,
  compactMeta,
  action,
  onClose,
  children,
}: {
  nodeKey: string
  kindClass: string
  kindLabel: string
  title: string
  metaLine: string
  compactMeta?: string
  action?: { label: string; onClick: () => void } | null
  onClose: () => void
  children?: ReactNode
}) {
  const { t } = useI18n()
  const [expandedKey, setExpandedKey] = useState<string | null>(null)
  const expanded = expandedKey === nodeKey
  const dragStartY = useRef<number | null>(null)

  const setExpanded = (next: boolean) => setExpandedKey(next ? nodeKey : null)
  const hasDetails = Boolean(children)

  const onHandlePointerDown = (e: React.PointerEvent) => {
    dragStartY.current = e.clientY
  }

  const onHandlePointerUp = (e: React.PointerEvent) => {
    const startY = dragStartY.current
    dragStartY.current = null
    if (startY === null) return
    const dy = e.clientY - startY
    if (dy < -SWIPE_THRESHOLD_PX) {
      if (hasDetails) setExpanded(true)
    } else if (dy > SWIPE_THRESHOLD_PX) {
      if (expanded && dy < SWIPE_CLOSE_PX) setExpanded(false)
      else onClose()
    }
  }

  const onHeadPointerDown = (e: React.PointerEvent) => {
    if (e.target instanceof HTMLElement && e.target.closest('button')) return
    dragStartY.current = e.clientY
  }

  return (
    <div
      className={`graph-card${expanded ? ' expanded' : ''}`}
      data-expanded={expanded ? 'true' : 'false'}
    >
      <button
        type="button"
        className="graph-sheet-handle"
        aria-label={expanded ? t('graph.sheetCollapse') : t('graph.sheetExpand')}
        aria-expanded={expanded}
        onClick={() => {
          if (hasDetails) setExpanded(!expanded)
        }}
        onPointerDown={onHandlePointerDown}
        onPointerUp={onHandlePointerUp}
        onPointerCancel={() => {
          dragStartY.current = null
        }}
      >
        <span className="graph-sheet-pill" aria-hidden="true" />
      </button>
      <div
        className="graph-card-head"
        onPointerDown={onHeadPointerDown}
        onPointerUp={onHandlePointerUp}
        onPointerCancel={() => {
          dragStartY.current = null
        }}
      >
        <span className={`kind ${kindClass}`}>{kindLabel}</span>
        <div className="graph-card-head-actions">
          {hasDetails && (
            <button
              type="button"
              className="button small ghost graph-sheet-toggle"
              onClick={() => setExpanded(!expanded)}
              aria-expanded={expanded}
            >
              {expanded ? t('graph.sheetLess') : t('graph.sheetDetails')}
            </button>
          )}
          {action && (
            <button
              type="button"
              className="button primary small graph-sheet-open"
              onClick={action.onClick}
            >
              {action.label}
            </button>
          )}
          <button
            type="button"
            className="icon-btn small ghost"
            onClick={onClose}
            aria-label={t('common.close')}
            data-tip={t('common.close')}
            data-tip-pos="top-end"
          >
            <CloseIcon size={14} />
          </button>
        </div>
      </div>
      <strong className="graph-card-title">{title}</strong>
      <small className="muted graph-card-compact-meta">{compactMeta ?? metaLine}</small>
      {hasDetails && <div className="graph-card-details">{children}</div>}
      <small className="muted graph-card-meta-line">{metaLine}</small>
      {action && (
        <div className="actions graph-card-desktop-actions">
          <button type="button" className="button primary small" onClick={action.onClick}>
            {action.label}
          </button>
        </div>
      )}
    </div>
  )
}
