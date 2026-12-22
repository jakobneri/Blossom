import { useState } from 'react'
import { text } from '../texte/index.ts'
import { teamQuelleMock } from './beispiel.ts'
import { teamQuelleLive } from './quelle.ts'
import './teams.css'
import { TeamWechsel } from './TeamWechsel.tsx'

const mock = import.meta.env.DEV && new URLSearchParams(location.search).get('mock') === '1'

/** Eigene Seite für den Wechsel, bis die Einstellungen (Bereich Team) ihn einbinden. */
export default function TeamsRoute() {
  const [aktiv, setAktiv] = useState<string | null>(null)
  return (
    <main className="neu-teams-seite">
      <h1 className="neu-teams-titel">{text('teams.title')}</h1>
      <TeamWechsel quelle={mock ? teamQuelleMock : teamQuelleLive} aktiv={aktiv} onWechsel={(id) => setAktiv(id)} />
    </main>
  )
}
