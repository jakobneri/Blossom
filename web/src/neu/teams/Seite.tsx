import { navigate } from '../kern/router.ts'
import { setBereich, useBereich } from '../kern/bereich.ts'
import { text } from '../texte/index.ts'
import { teamQuelleMock } from './beispiel.ts'
import { teamQuelleLive } from './quelle.ts'
import './teams.css'
import { TeamWechsel } from './TeamWechsel.tsx'

const mock = import.meta.env.DEV && new URLSearchParams(location.search).get('mock') === '1'
const quelle = mock ? teamQuelleMock : teamQuelleLive

/** Übersicht der Bereiche mit Stand der Felder; der Wechsel gilt überall (Anzeige oben links). */
export default function TeamsRoute() {
  const { id } = useBereich()
  const wechseln = async (neu: string | null, nurLesen: boolean) => {
    const name = neu ? ((await quelle.workspaces()).find((w) => w.id === neu)?.name ?? null) : null
    if (setBereich({ id: neu, name, nurLesen })) navigate('')
  }
  return (
    <main className="neu-teams-seite">
      <h1 className="neu-teams-titel">{text('teams.title')}</h1>
      <TeamWechsel quelle={quelle} aktiv={id} onWechsel={(neu, nurLesen) => void wechseln(neu, nurLesen)} />
    </main>
  )
}
