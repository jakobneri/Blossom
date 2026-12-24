// Die Leiste: Suchen, Speichern und das Ziel wählen. Größe und Lage setzt die Bühne.
import type { CSSProperties, FormEvent, KeyboardEvent, ReactNode, Ref } from 'react'
import type { Route } from '../eintrag/route.ts'
import Symbol, { type SymbolName } from '../kern/Symbol.tsx'
import type { TypingGroup } from './szene.ts'
import { useEntwurf } from '../kern/bereich.ts'

export interface Pill {
  label: string
  /** Farbe des Zielfelds; ohne Ziel die Farbe für Neues. */
  color?: string
  ink?: string
  /** Unterstrichen statt gefüllt. */
  quiet?: boolean
  onTap: () => void
}

/** Nur ein Symbol, ohne Kreis und Rand. Der Name steht als aria-label und als Tooltip. */
export interface Tool {
  label: string
  icon: SymbolName
  onTap: () => void
}

interface Props {
  form: Ref<HTMLFormElement>
  input: Ref<HTMLTextAreaElement>
  value: string
  lines: number
  scale: number
  placeholder: string
  label: string
  /** Frage oder Fehler über dem Text. */
  line: ReactNode
  /** Am Handy: Text und Knöpfe in eigenen Zeilen. */
  stacked: boolean
  side: Pill | null
  main: Pill | null
  /** Symbole der Leiste, solange nichts getippt ist. */
  tools: Tool[]
  busy: boolean
  /** Treffer, die in keinem Feld liegen. */
  groups: TypingGroup[]
  onOpen: (route: Route) => void
  onChange: (value: string) => void
  /** Eingabetaste; `force` mit Strg oder Cmd. */
  onEnter: (force: boolean) => void
}

export default function Leiste(p: Props) {
  useEntwurf(p.value.trim() !== '')
  const key = (e: KeyboardEvent) => {
    if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
    e.preventDefault()
    if (!p.busy) p.onEnter(e.ctrlKey || e.metaKey)
  }
  const submit = (e: FormEvent) => e.preventDefault()
  const button = (pill: Pill, className: string) => (
    <button
      type="button"
      className={`${className}${pill.quiet ? ' schlicht' : ''}`}
      style={pill.quiet ? undefined : { background: pill.color ?? 'var(--new)', color: pill.ink ?? 'var(--new-ink)' }}
      disabled={p.busy}
      onClick={pill.onTap}
    >
      {pill.label}
    </button>
  )
  return (
    <form
      ref={p.form}
      className={`leiste${p.stacked ? ' voll' : ''}`}
      role="search"
      aria-busy={p.busy}
      onSubmit={submit}
      style={{ '--s': p.scale, '--zeilen': p.lines } as CSSProperties}
    >
      {p.line && (
        <p className="frage" role="status">
          {p.line}
        </p>
      )}
      <div className="reihe">
        <textarea
          ref={p.input}
          rows={1}
          value={p.value}
          onChange={(e) => p.onChange(e.target.value)}
          onKeyDown={key}
          placeholder={p.placeholder}
          aria-label={p.label}
          autoComplete="off"
          spellCheck={false}
          enterKeyHint="go"
        />
        {p.side && button({ ...p.side, quiet: true }, 'anders')}
        {p.main && button(p.main, 'tun')}
        {!p.main && !p.side && p.tools.length > 0 && (
          <div className="werkzeuge" role="group">
            {p.tools.map((t) => (
              <button key={t.icon} type="button" className="werkzeug" aria-label={t.label} title={t.label} onClick={t.onTap}>
                <Symbol name={t.icon} />
              </button>
            ))}
          </div>
        )}
      </div>
      {p.groups.map((g) => (
        <div key={g.label} className={`gruppe${g.code ? ' code' : ''}`} role="group" aria-label={g.label}>
          <span>{g.label}</span>
          {g.items.map((item, i) => (
            <button key={i} type="button" className="eins" onClick={() => p.onOpen(item.route)}>
              {item.label}
            </button>
          ))}
          {g.more && (
            <button type="button" className="rest" onClick={() => p.onOpen(g.more!.route)}>
              {g.more.label}
            </button>
          )}
        </div>
      ))}
    </form>
  )
}
