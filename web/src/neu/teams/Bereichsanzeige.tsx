// Immer sichtbar oben links: wo man gerade ist (Persönlich oder Team). Antippen öffnet die Auswahl.
import { useCallback, useEffect, useState } from 'react'
import type { Workspace, WorkspaceRole } from '../../api.ts'
import { request } from '../kern/api.ts'
import { bereich, entwuerfeOffen, PERSOENLICH, setBereich, useBereich, type Bereich } from '../kern/bereich.ts'
import { text } from '../texte/index.ts'
import './bereich.css'

interface Verbindung {
  id: string
  name: string
}
interface FremdesTeam {
  id: string
  name: string
  slug: string
  role: string
}

/** Eine wählbare Zeile: Persönlich, ein Team dieses Servers oder ein Team auf einem verbundenen Server. */
export interface Wahl extends Bereich {
  role: WorkspaceRole | null
  /** Name des verbundenen Servers; `null` = dieser Server. */
  server: string | null
}

const ROLLEN: WorkspaceRole[] = ['guest', 'member', 'admin', 'owner']
const rolle = (r: string): WorkspaceRole => (ROLLEN.includes(r as WorkspaceRole) ? (r as WorkspaceRole) : 'guest')

async function laden(): Promise<{ wahlen: Wahl[]; fern: Set<string>; unerreichbar: Set<string> }> {
  const [ws, verbindungen] = await Promise.all([
    request<Workspace[]>('GET', '/workspaces'),
    request<Verbindung[]>('GET', '/remote-instances').catch(() => [] as Verbindung[]),
  ])
  const wahlen: Wahl[] = [{ ...PERSOENLICH, role: null, server: null }]
  for (const w of ws.filter((x) => x.kind === 'team').sort((a, b) => a.name.localeCompare(b.name, 'de'))) {
    wahlen.push({ id: w.id, name: w.name, nurLesen: w.role === 'guest', role: w.role, server: null })
  }
  const fern = new Set(verbindungen.map((v) => v.id))
  const unerreichbar = new Set<string>()
  await Promise.all(
    verbindungen.map(async (v) => {
      try {
        const teams = await request<FremdesTeam[]>('GET', `/remote-instances/${v.id}/teams`)
        for (const t of teams) wahlen.push({ id: `remote:${v.id}/${t.slug}`, name: t.name, nurLesen: t.role === 'guest', role: rolle(t.role), server: v.name })
      } catch {
        unerreichbar.add(v.id)
      }
    }),
  )
  return { wahlen, fern, unerreichbar }
}

/** Gleicht die gemerkte Wahl mit dem aktuellen Stand ab: Team entfällt → Persönlich, Rolle geändert → übernehmen. */
function abgleichen(l: { wahlen: Wahl[]; fern: Set<string>; unerreichbar: Set<string> }): boolean {
  const jetzt = bereich()
  if (jetzt.id === null) return false
  const treffer = l.wahlen.find((w) => w.id === jetzt.id)
  if (treffer) return setBereich({ id: treffer.id, name: treffer.name, nurLesen: treffer.nurLesen })
  const verbindung = /^remote:([^/]+)\//.exec(jetzt.id)?.[1]
  // Verbindung besteht, ist aber gerade nicht erreichbar: Bereich behalten, nur lesen.
  if (verbindung && l.fern.has(verbindung) && l.unerreichbar.has(verbindung)) return setBereich({ ...jetzt, nurLesen: true })
  return setBereich(PERSOENLICH)
}

export default function Bereichsanzeige({ onWechsel }: { onWechsel: () => void }) {
  const jetzt = useBereich()
  const [offen, setOffen] = useState(false)
  const [liste, setListe] = useState<Wahl[] | null>(null)
  const [fehler, setFehler] = useState(false)
  const [frage, setFrage] = useState<Wahl | null>(null)

  const neu = useCallback(async () => {
    try {
      const l = await laden()
      setListe(l.wahlen)
      setFehler(false)
      if (abgleichen(l)) onWechsel()
    } catch {
      setFehler(true)
    }
  }, [onWechsel])

  useEffect(() => void neu(), [neu])
  useEffect(() => {
    if (offen) void neu()
  }, [offen, neu])

  const waehlen = (w: Wahl, bestaetigt = false) => {
    if (w.id === jetzt.id) return setOffen(false)
    if (!bestaetigt && entwuerfeOffen()) return setFrage(w)
    setFrage(null)
    setOffen(false)
    if (setBereich({ id: w.id, name: w.name, nurLesen: w.nurLesen })) onWechsel()
  }

  const inTeam = jetzt.id !== null
  const name = jetzt.name ?? text('teams.personal')
  const label = jetzt.nurLesen ? text('bereich.readOnly', { name }) : name

  return (
    <div className="neu-bereich">
      <button type="button" className={`b-pille${inTeam ? " b-team" : ""}`} aria-haspopup="dialog" aria-expanded={offen} onClick={() => setOffen(!offen)}>
        <span>{label}</span>
        <span aria-hidden="true"> ▾</span>
      </button>
      {offen && (
        <div className="b-auswahl" role="dialog" aria-label={text('bereich.title')}>
          {frage ? (
            <>
              <p>{text('bereich.draft')}</p>
              <div className="b-zeile">
                <button type="button" className="b-ja" onClick={() => waehlen(frage, true)}>
                  {text('bereich.switch')}
                </button>
                <button type="button" onClick={() => setFrage(null)}>
                  {text('bereich.stay')}
                </button>
              </div>
            </>
          ) : (
            <>
              <ul role="radiogroup" aria-label={text('teams.switchTo')}>
                {(liste ?? [{ ...PERSOENLICH, role: null, server: null }]).map((w) => (
                  <li key={w.id ?? 'persoenlich'}>
                    <button type="button" role="radio" aria-checked={w.id === jetzt.id} onClick={() => waehlen(w)}>
                      <strong>{w.name ?? text('teams.personal')}</strong>
                      <small>
                        {w.server ? `${w.server}` : ''}
                        {w.server && w.role ? ' · ' : ''}
                        {w.role ? text(`teams.role.${w.role}`) : ''}
                        {w.nurLesen ? ` · ${text('teams.readOnly')}` : ''}
                      </small>
                    </button>
                  </li>
                ))}
              </ul>
              {liste && liste.length === 1 && <p>{text('teams.none')}</p>}
              {fehler && <p role="alert">{text('bereich.loadFailed')}</p>}
              <p className="b-fuss">{text('bereich.hint')}</p>
            </>
          )}
        </div>
      )}
    </div>
  )
}
