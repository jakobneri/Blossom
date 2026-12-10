import { useEffect, useLayoutEffect, useRef, useState } from 'react'

export interface MenuEntry {
  id: string
  label: string
  shortcut?: string
  danger?: boolean
  disabled?: boolean
  onSelect: () => void
}

export interface MenuState {
  title: string
  x: number
  y: number
  entries: MenuEntry[]
}

/**
 * Aktionsmenü: Popover an der Klick-/Zeilenposition am Desktop,
 * Bottom Sheet mit großen Touch-Zeilen am Handy.
 */
export default function ContextMenu({
  menu,
  onClose,
}: {
  menu: MenuState | null
  onClose: () => void
}) {
  const panelRef = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 })

  useLayoutEffect(() => {
    if (!menu || !panelRef.current) return
    const rect = panelRef.current.getBoundingClientRect()
    const pad = 8
    const left = Math.min(Math.max(pad, menu.x), Math.max(pad, window.innerWidth - rect.width - pad))
    const top = Math.min(Math.max(pad, menu.y), Math.max(pad, window.innerHeight - rect.height - pad))
    setPos({ left, top })
  }, [menu])

  useEffect(() => {
    if (!menu) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        onClose()
      }
    }
    addEventListener('keydown', onKey, true)
    return () => removeEventListener('keydown', onKey, true)
  }, [menu, onClose])

  useEffect(() => {
    if (!menu) return
    const first = panelRef.current?.querySelector<HTMLButtonElement>('button:not(:disabled)')
    first?.focus()
  }, [menu])

  if (!menu) return null

  return (
    <div
      className="fs-menu-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose()
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        onClose()
      }}
    >
      <div
        ref={panelRef}
        className="fs-menu"
        role="menu"
        aria-label={menu.title}
        style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
      >
        <div className="fs-menu-handle" aria-hidden="true" />
        <div className="fs-menu-title">{menu.title}</div>
        <div className="fs-menu-items">
          {menu.entries.map((entry) => (
            <button
              key={entry.id}
              type="button"
              role="menuitem"
              className={`fs-menu-item${entry.danger ? ' danger' : ''}`}
              disabled={entry.disabled}
              onClick={() => {
                onClose()
                entry.onSelect()
              }}
            >
              <span>{entry.label}</span>
              {entry.shortcut && <kbd className="menu-shortcut">{entry.shortcut}</kbd>}
            </button>
          ))}
        </div>
        <button type="button" className="fs-menu-cancel" onClick={onClose}>
          Abbrechen
        </button>
      </div>
    </div>
  )
}

export interface DeleteConfirmState {
  title: string
  detail: string
  onConfirm: () => Promise<void> | void
}

/** Kurzer Bestätigungsdialog für Ordner mit Inhalt („Landet im Papierkorb“). */
export function ConfirmDeleteDialog({
  state,
  onClose,
}: {
  state: DeleteConfirmState | null
  onClose: () => void
}) {
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!state) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busy) onClose()
    }
    addEventListener('keydown', onKey)
    return () => removeEventListener('keydown', onKey)
  }, [state, busy, onClose])

  if (!state) return null

  const confirm = async () => {
    if (busy) return
    setBusy(true)
    try {
      await state.onConfirm()
      onClose()
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      className="code-graph-dialog-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onClose()
      }}
    >
      <div className="code-graph-dialog" role="dialog" aria-modal="true" aria-labelledby="fs-del-title">
        <h3 id="fs-del-title">{state.title}</h3>
        <p className="muted">{state.detail}</p>
        <div className="actions code-graph-dialog-actions">
          <button type="button" className="button" disabled={busy} onClick={onClose}>
            Abbrechen
          </button>
          <button type="button" className="button danger code-graph-confirm-delete" disabled={busy} onClick={confirm}>
            {busy ? 'Löscht …' : 'Löschen'}
          </button>
        </div>
      </div>
    </div>
  )
}
