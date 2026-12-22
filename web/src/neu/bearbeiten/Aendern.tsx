// Titel und Text eines Eintrags an Ort und Stelle ändern; Notizen und Agent-Wissen sehen gleich aus.
import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { EntryDetail } from '../api-typen.ts'
import { ApiError, errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { text } from '../texte/index.ts'
import './bearbeiten.css'

interface Props {
  entry: EntryDetail
  /** Zeigt den Text wie auf der Seite (Verbindungen, Befehle, Schritte). */
  preview: (value: string) => ReactNode
  /** `changed`: Es wurde gespeichert, die Seite lädt neu. */
  onDone: (changed: boolean) => void
}

export default function Aendern({ entry, preview, onDone }: Props) {
  const { api } = useNeu()
  const [title, setTitle] = useState(entry.title)
  const [body, setBody] = useState(entry.text)
  const [view, setView] = useState<'write' | 'preview'>('write')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** Stand, gegen den gespeichert wird; nach einem Konflikt der neue. */
  const [version, setVersion] = useState(entry.version)
  const [conflict, setConflict] = useState<EntryDetail | null>(null)
  const first = useRef<HTMLInputElement>(null)
  const area = useRef<HTMLTextAreaElement>(null)
  // Bei Agent-Wissen steht der Titel in der ersten Zeile des Texts.
  const own = entry.kind === 'note'

  useEffect(() => (own ? first : area).current?.focus(), [own])

  const save = async (against = version) => {
    setBusy(true)
    setError(null)
    try {
      await api.update(entry.kind, entry.id, { version: against, ...(own ? { title: title.trim() } : {}), text: body })
      onDone(true)
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        // Neuen Stand holen, damit man entscheiden kann.
        try {
          setConflict(await api.entry(entry.kind, entry.id))
        } catch (again) {
          setError(errorText(text('bearbeiten.failed'), again))
        }
      } else setError(errorText(text('bearbeiten.failed'), e))
      setBusy(false)
    }
  }

  const empty = own && !title.trim()
  return (
    <form
      className="aendern"
      onSubmit={(e) => {
        e.preventDefault()
        if (!busy && !empty) void save()
      }}
      onKeyDown={(e) => {
        // Escape gilt hier dem Formular, nicht der Seite dahinter.
        if (e.key === 'Escape') {
          e.stopPropagation()
          onDone(false)
        } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !busy && !empty) {
          e.preventDefault()
          void save()
        }
      }}
    >
      {own && (
        <label>
          <span>{text('bearbeiten.title')}</span>
          <input ref={first} value={title} onChange={(e) => setTitle(e.target.value)} maxLength={200} />
        </label>
      )}
      <div className="reiter" role="tablist">
        {(['write', 'preview'] as const).map((v) => (
          <button key={v} type="button" role="tab" aria-selected={view === v} onClick={() => setView(v)}>
            {text(v === 'write' ? 'bearbeiten.write' : 'bearbeiten.preview')}
          </button>
        ))}
      </div>
      {view === 'write' ? (
        <label>
          <span className="nur-lesen">{text('bearbeiten.text')}</span>
          <textarea ref={area} value={body} onChange={(e) => setBody(e.target.value)} rows={Math.min(24, Math.max(8, body.split('\n').length + 2))} />
        </label>
      ) : (
        <div className="vorschau">{preview(body)}</div>
      )}
      {conflict && (
        <div className="konflikt" role="alert">
          <p>{text('bearbeiten.conflict')}</p>
          <div>
            <button
              type="button"
              onClick={() => {
                setTitle(conflict.title)
                setBody(conflict.text)
                setVersion(conflict.version)
                setConflict(null)
              }}
            >
              {text('bearbeiten.reload')}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                const against = conflict.version
                setVersion(against)
                setConflict(null)
                void save(against)
              }}
            >
              {text('bearbeiten.keep')}
            </button>
          </div>
        </div>
      )}
      {error && <p role="alert">{error}</p>}
      <div className="tun">
        <button type="submit" disabled={busy || empty}>
          {text(busy ? 'bearbeiten.saving' : 'bearbeiten.save')}
        </button>
        <button type="button" onClick={() => onDone(false)}>
          {text('bearbeiten.cancel')}
        </button>
        <span className="leise">{text('bearbeiten.hint')}</span>
      </div>
    </form>
  )
}
