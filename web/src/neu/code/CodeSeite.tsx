import { useEffect, useMemo, useState } from 'react'
import { text } from '../texte/index.ts'
import { detailVon, kurzPfad } from './modell.ts'
import { StellenGruppe } from './CodeStellen.tsx'
import type { CodeQuelle } from './quelle.ts'
import type { CodeAnsicht } from './typen.ts'
import './code.css'

function reichweiteText(n: number, dateien: number) {
  const files = dateien === 1 ? text('code.oneFile') : text('code.files', { n: dateien })
  return n === 1 ? text('code.reach1', { files }) : text('code.reachN', { n, files })
}

/** Eine Stelle im Code: Signatur, bekannte Aufrufer, was sie aufruft, was darin liegt. */
export function CodeSeite({
  quelle,
  graphId,
  stelleKey,
  onOpen,
  onBack,
}: {
  quelle: CodeQuelle
  graphId?: string
  stelleKey: string
  onOpen: (key: string) => void
  onBack?: () => void
}) {
  const [ansicht, setAnsicht] = useState<CodeAnsicht | null | undefined>(undefined)
  const [fehler, setFehler] = useState<string | null>(null)
  const [kopiert, setKopiert] = useState(false)

  useEffect(() => {
    let aktuell = true
    quelle
      .ansicht(graphId)
      .then((a) => aktuell && setAnsicht(a))
      .catch((e: unknown) => aktuell && setFehler(e instanceof Error ? e.message : String(e)))
    return () => {
      aktuell = false
    }
  }, [quelle, graphId])

  const d = useMemo(() => (ansicht ? detailVon(ansicht, stelleKey) : null), [ansicht, stelleKey])

  if (fehler) return <p role="alert">{text('code.loadFailed', { reason: fehler })}</p>
  if (ansicht === undefined) return <p>{text('code.loading')}</p>
  if (!d) return <p className="neu-code-leer">{text('code.empty')}</p>

  const { stelle: s } = d
  const ort = s.datei ? `${kurzPfad(s.datei)}${s.zeile ? `:${s.zeile}` : ''}` : null
  const hier = s.datei
  const kopieren = () => {
    if (!s.datei) return
    void navigator.clipboard?.writeText(`${s.datei}${s.zeile ? `:${s.zeile}` : ''}`).then(() => {
      setKopiert(true)
      setTimeout(() => setKopiert(false), 1500)
    })
  }

  const hatAufrufer = d.aufrufer.length + d.verwendungen.length + d.importiertVon.length > 0
  const kinderTitel = s.kind === 'file' ? text('code.group.inside') : s.kind === 'class' || s.kind === 'struct' ? text('code.group.methods') : text('code.group.inside')

  return (
    <article className="neu-code-seite">
      {onBack && (
        <button type="button" className="neu-code-zurueck" onClick={onBack}>
          {text('code.back')}
        </button>
      )}
      <div className="neu-code-haupt">
      <p className="neu-code-art">
        {d.eltern && s.kind !== 'file' ? text('code.kindOf', { kind: text(`code.kind.${s.kind}`) }) : text(`code.kind.${s.kind}`)}
        {d.eltern && s.kind !== 'file' && (
          <>
            {' '}
            <button type="button" className="neu-code-mehr" onClick={() => onOpen(d.eltern!.key)}>
              {d.eltern.name}
            </button>
          </>
        )}
      </p>
      <header className="neu-code-name">
        <h1>{s.name}</h1>
        {s.signatur && s.signatur !== s.name && <p className="neu-code-sig">{s.signatur}</p>}
        {ort && (
          <button type="button" className="neu-code-ortknopf" onClick={kopieren}>
            {kopiert ? text('code.copied') : ort}
          </button>
        )}
      </header>
      {s.doku ? <p className="neu-code-lead">{s.doku}</p> : <p className="neu-code-leise">{text('code.noDoc')}</p>}
      <div className="neu-code-spalten">
        <div>
          <StellenGruppe titel={text('code.group.callers')} stellen={d.aufrufer} hier={hier} onOpen={onOpen} />
          <StellenGruppe
            titel={s.kind === 'class' || s.kind === 'struct' ? text('code.group.usages') : text('code.group.mentioned')}
            stellen={d.verwendungen}
            hier={hier}
            onOpen={onOpen}
          />
          <StellenGruppe titel={text('code.group.importedBy')} stellen={d.importiertVon} onOpen={onOpen} />
          {!hatAufrufer && (
            <section className="neu-code-gruppe">
              <h3>{text('code.group.callers')}</h3>
              <p>{text('code.noCallers')}</p>
            </section>
          )}
        </div>
        <div>
          <StellenGruppe titel={kinderTitel} stellen={d.kinder} hier={hier} onOpen={onOpen} />
          <StellenGruppe titel={text('code.group.calls')} stellen={d.ruftAuf} hier={hier} onOpen={onOpen} />
          <StellenGruppe titel={text('code.group.uses')} stellen={d.benutzt} hier={hier} onOpen={onOpen} />
          <StellenGruppe titel={text('code.group.imports')} stellen={d.importiert} onOpen={onOpen} />
        </div>
      </div>
      </div>
      <footer>
        {d.reichweite && d.reichweite.stellen > 0 && (
          <p>{reichweiteText(d.reichweite.stellen, d.reichweite.dateien)}</p>
        )}
        <p className="neu-code-leise">
          {text('code.graphNote')}
          {ansicht?.commit ? ` ${text('code.asOf', { commit: ansicht.commit })}` : ''}
        </p>
      </footer>
    </article>
  )
}
