import { useState } from 'react'
import { text } from '../texte/index.ts'
import { kurzPfad } from './modell.ts'
import type { Stelle } from './typen.ts'
import './code.css'

/** Eine Stelle als Treffer: Name, was sie macht, wo sie liegt. */
export function StellenZeile({ s, onOpen }: { s: Stelle; onOpen: (key: string) => void }) {
  return (
    <button type="button" className="neu-code-stelle" onClick={() => onOpen(s.key)}>
      <code>{s.name}</code>
      <span className="neu-code-beschr">{s.doku ?? ''}</span>
      <span className="neu-code-ort">
        {s.datei ? kurzPfad(s.datei) + (s.zeile ? `:${s.zeile}` : '') : text('code.external')}
      </span>
    </button>
  )
}

/** Trefferliste der Code-Suche. Ein Tipp öffnet die Stelle. */
export function CodeTreffer({ stellen, onOpen }: { stellen: Stelle[]; onOpen: (key: string) => void }) {
  if (!stellen.length) return <p className="neu-code-leer">{text('code.empty')}</p>
  return (
    <div className="neu-code-treffer">
      <p className="neu-code-kopf">{stellen.length === 1 ? text('code.hits1') : text('code.hits', { n: stellen.length })}</p>
      {stellen.map((s) => (
        <StellenZeile key={s.key} s={s} onOpen={onOpen} />
      ))}
    </div>
  )
}

/** Gruppe mit Überschrift. Ab mehr als `max + 2` Stellen klappt „und n weitere“ den Rest auf. */
export function StellenGruppe({
  titel,
  stellen,
  hier,
  onOpen,
  max = 9,
}: {
  titel: string
  stellen: Stelle[]
  /** Datei der geöffneten Stelle: dort steht nur „Zeile n“. */
  hier?: string | null
  onOpen: (key: string) => void
  max?: number
}) {
  const [alle, setAlle] = useState(false)
  const imRepo = stellen.filter((s) => s.datei !== null)
  const aussen = stellen.filter((s) => s.datei === null)
  if (!stellen.length) return null
  const zeigen = alle || imRepo.length <= max + 2 ? imRepo : imRepo.slice(0, max)
  return (
    <section className="neu-code-gruppe">
      <h3>
        {titel}
        {stellen.length > 3 && <small>{stellen.length}</small>}
      </h3>
      <ul>
        {zeigen.map((s) => (
          <li key={s.key}>
            <button type="button" onClick={() => onOpen(s.key)}>
              <code>{s.name}</code>
              <span>
                {s.datei === hier && s.zeile ? text('code.line', { n: s.zeile }) : s.datei ? kurzPfad(s.datei) : ''}
              </span>
            </button>
          </li>
        ))}
      </ul>
      {zeigen.length < imRepo.length && (
        <button type="button" className="neu-code-mehr" onClick={() => setAlle(true)}>
          {text('code.more', { n: imRepo.length - zeigen.length })}
        </button>
      )}
      {aussen.length > 0 && (
        <p className="neu-code-aussen">
          {imRepo.length ? `${text('code.external')}: ` : ''}
          {aussen.map((s) => s.name).join(', ')}
        </p>
      )}
    </section>
  )
}
