// Wege: die Liste auf der Code-Seite und ein Weg als Kette von Schritten.
import { useState, type CSSProperties } from 'react'
import { useLoad } from '../eintrag/laden.ts'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { navigate } from '../kern/router.ts'
import { text } from '../texte/index.ts'
import { wege, type WegStep } from './wege.ts'

/** Farbe des Feldes mit dem Namen des Hauptworts; ohne Treffer die Farbe des Punktes. */
function useFarbe(): (color: string) => CSSProperties {
  const { api, dark } = useNeu()
  const { data } = useLoad(() => api.fields(), 'wege-felder')
  return (color) => {
    const f = data?.fields.find((x) => x.name.toLowerCase() === color)
    if (!f) return {}
    return { background: dark ? f.tones.evening : f.tones.day, color: dark ? f.tones.text_evening : f.tones.text_day }
  }
}

export function WegListe() {
  const farbe = useFarbe()
  const { data, error } = useLoad(wege.list, 'wege')
  if (error) return <p role="alert">{errorText(text('code.loadFailed', { reason: '' }), error)}</p>
  if (!data || data.length === 0) return null
  return (
    <section className="neu-wege" aria-label={text('wege.title')}>
      <h2 className="neu-code-kopf">{text('wege.title')}</h2>
      <ul>
        {data.map((w) => (
          <li key={w.id}>
            <button type="button" className="neu-weg-karte" style={farbe(w.color)} onClick={() => navigate(`code/wege/${w.id}`)}>
              <b>{w.title}</b>
              <span>{w.summary}</span>
              <small>{text('wege.count', { steps: w.steps, gaps: w.gaps })}</small>
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}

export function WegSeite({ id }: { id: string }) {
  const farbe = useFarbe()
  const { data, error } = useLoad(() => wege.get(id), `weg-${id}`)
  const [offen, setOffen] = useState<string | null>(null)
  if (error) return <p role="alert">{errorText(text('code.loadFailed', { reason: '' }), error)}</p>
  if (!data) return <p className="message">{text('code.loading')}</p>

  const schritt = (s: WegStep, key: string, nummer: number, klein = false) => {
    const lücke = s.gap !== null
    const auf = offen === key
    return (
      <li key={key} className={`neu-weg-schritt${klein ? ' klein' : ''}`}>
        <span className="neu-weg-nr" aria-hidden="true">{nummer}</span>
        <button
          type="button"
          className={`neu-weg-karte-schritt${lücke ? ' luecke' : ''}`}
          aria-expanded={auf}
          onClick={() => setOffen(auf ? null : key)}
        >
          <b>{s.title}</b>
          {s.symbol && <code>{s.symbol}</code>}
          {lücke && <em>{text('wege.gap')}</em>}
        </button>
        {auf && (
          <div className="neu-weg-detail">
            {s.file && (
              <code className="neu-weg-ort">
                {s.file}
                {s.line ? `:${s.line}` : ''}
              </code>
            )}
            {s.signature && <pre>{s.signature}</pre>}
            <p>{s.doc ?? s.note ?? text('wege.nodoc')}</p>
            {s.doc && s.note && <p>{s.note}</p>}
            {s.gap && <p className="neu-weg-luecke-text">{s.gap}</p>}
          </div>
        )}
      </li>
    )
  }

  return (
    <main className="neu-code-treffer neu-weg" style={farbe(data.color)}>
      <button type="button" className="neu-code-zurueck" onClick={() => navigate('code')}>
        {text('code.back')}
      </button>
      <h1 className="neu-code-titel">{data.title}</h1>
      <p className="neu-code-lead">{data.summary}</p>
      {!data.graph_found && <p className="neu-code-leise">{text('wege.nograph', { graph: data.graph })}</p>}
      <ol className="neu-weg-kette">
        {data.steps.map((s, i) => (
          <div key={i}>
            {schritt(s, `${i}`, i + 1)}
            {s.branches.map((b, j) => (
              <div className="neu-weg-zweig" key={j}>
                <h3>{b.label}</h3>
                <ol>{b.steps.map((z, k) => schritt(z, `${i}:${j}:${k}`, k + 1, true))}</ol>
              </div>
            ))}
          </div>
        ))}
      </ol>
      {data.built_at_commit && <p className="neu-code-leise">{text('code.asOf', { commit: data.built_at_commit.slice(0, 7) })}</p>}
    </main>
  )
}
