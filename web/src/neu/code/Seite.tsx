import { useEffect, useMemo, useState } from 'react'
import { usePath } from '../kern/router.ts'
import { text } from '../texte/index.ts'
import './code.css'
import { CodeSeite } from './CodeSeite.tsx'
import { CodeTreffer } from './CodeStellen.tsx'
import { WegListe, WegSeite } from './Wege.tsx'
import { stellenSuchen } from './modell.ts'
import { codeQuelleLive, codeQuelleMock } from './quelle.ts'
import type { CodeAnsicht } from './typen.ts'

const mock = import.meta.env.DEV && new URLSearchParams(location.search).get('mock') === '1'

/** Eigene Seite für die Code-Suche, bis die Suchleiste des Kerns Code als Treffer einbindet. */
export default function CodeRoute() {
  const weg = /^code\/wege\/([^/]+)$/.exec(usePath())?.[1]
  if (weg) return <WegSeite id={decodeURIComponent(weg)} />
  return <CodeSuche />
}

function CodeSuche() {
  const quelle = mock ? codeQuelleMock : codeQuelleLive
  const [ansicht, setAnsicht] = useState<CodeAnsicht | null>(null)
  const [frage, setFrage] = useState('')
  const [offen, setOffen] = useState<string | null>(null)
  const [fehler, setFehler] = useState<string | null>(null)

  useEffect(() => {
    quelle.ansicht().then(setAnsicht).catch((e: unknown) => setFehler(e instanceof Error ? e.message : String(e)))
  }, [quelle])

  const treffer = useMemo(() => (ansicht ? stellenSuchen(ansicht, frage) : []), [ansicht, frage])

  if (fehler) return <p role="alert">{text('code.loadFailed', { reason: fehler })}</p>
  if (offen) {
    return <CodeSeite quelle={quelle} stelleKey={offen} onOpen={setOffen} onBack={() => setOffen(null)} />
  }
  return (
    <main className="neu-code-treffer">
      <h1 className="neu-code-titel">{text('code.title')}</h1>
      <input
        type="search"
        value={frage}
        onChange={(e) => setFrage(e.target.value)}
        aria-label={text('code.title')}
        autoFocus
      />
      {frage.trim() === '' ? <WegListe /> : <CodeTreffer stellen={treffer} onOpen={setOffen} />}
    </main>
  )
}
