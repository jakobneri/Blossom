import { useEffect, useRef, useState } from 'react'
import { api } from '../api.ts'
import { useDebounced } from '../hooks.ts'
import { navigate } from '../router.ts'
import Snippet from '../components/Snippet.tsx'

interface QuickItem {
  id: string
  title: string
  path?: string | null
  snippet?: string
}

export default function QuickSwitcher({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  if (!open) return null
  return <QuickSwitcherDialog onClose={onClose} />
}

function QuickSwitcherDialog({ onClose }: { onClose: () => void }) {
  const [q, setQ] = useState('')
  const [result, setResult] = useState<{ term: string; items: QuickItem[] } | null>(null)
  const [activeIdx, setActiveIdx] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)
  const debounced = useDebounced(q.trim(), 180)

  useEffect(() => {
    requestAnimationFrame(() => inputRef.current?.focus())
  }, [])

  useEffect(() => {
    let stale = false
    const req = debounced
      ? api.search(debounced, 'notes', 15).then((hits) =>
          hits.map((h) => ({ id: h.id, title: h.title, path: h.path, snippet: h.snippet })),
        )
      : api.notes({ limit: 12 }).then((notes) =>
          notes.map((n) => ({ id: n.id, title: n.title, path: n.path })),
        )
    req
      .then((res) => {
        if (stale) return
        setResult({ term: debounced, items: res })
        setActiveIdx(0)
      })
      .catch(() => {
        if (!stale) setResult({ term: debounced, items: [] })
      })
    return () => {
      stale = true
    }
  }, [debounced])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        onClose()
      }
    }
    addEventListener('keydown', onKey, true)
    return () => removeEventListener('keydown', onKey, true)
  }, [onClose])

  const loading = result === null || result.term !== debounced || debounced !== q.trim()
  const trimmedQ = q.trim().toLowerCase()
  const items = (result?.items ?? []).filter(
    (item) =>
      !trimmedQ ||
      result?.term === q.trim() ||
      item.title.toLowerCase().includes(trimmedQ) ||
      (item.path ?? '').toLowerCase().includes(trimmedQ),
  )

  const choose = (item: QuickItem) => {
    onClose()
    navigate({ page: 'note', id: item.id })
  }

  return (
    <div
      className="fs-picker-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose()
      }}
    >
      <div className="fs-quick" role="dialog" aria-modal="true" aria-label="Schnellwechsler">
        <div className="fs-quick-head">
          <input
            ref={inputRef}
            type="search"
            placeholder="Notiz schnell öffnen …"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault()
                setActiveIdx((i) => (items.length ? (i + 1) % items.length : 0))
              } else if (e.key === 'ArrowUp') {
                e.preventDefault()
                setActiveIdx((i) => (items.length ? (i - 1 + items.length) % items.length : 0))
              } else if (e.key === 'Enter' && items[activeIdx]) {
                e.preventDefault()
                choose(items[activeIdx])
              }
            }}
            aria-label="Notiz suchen"
          />
          <button type="button" className="icon" onClick={onClose} aria-label="Schließen">
            ×
          </button>
        </div>
        <ul className="fs-quick-list" role="listbox" aria-label="Suchergebnisse">
          {loading && items.length === 0 && <li className="muted fs-quick-empty">Sucht …</li>}
          {!loading && items.length === 0 && <li className="muted fs-quick-empty">Keine Notizen gefunden.</li>}
          {items.map((item, idx) => (
            <li key={item.id}>
              <button
                type="button"
                role="option"
                aria-selected={idx === activeIdx}
                className={`fs-quick-item${idx === activeIdx ? ' active' : ''}`}
                onMouseEnter={() => setActiveIdx(idx)}
                onClick={() => choose(item)}
              >
                <strong>{item.title}</strong>
                {item.path && <small className="muted">{item.path}</small>}
                {item.snippet && <Snippet text={item.snippet} />}
              </button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  )
}
