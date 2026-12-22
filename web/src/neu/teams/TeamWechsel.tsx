import { useEffect, useState } from 'react'
import { text } from '../texte/index.ts'
import { aktiveId, sortiert, zeileVon } from './modell.ts'
import type { TeamQuelle, TeamZeile } from './typen.ts'
import './teams.css'

/** Wechsel zwischen Persönlich und den Teams, in den Einstellungen. Jedes Team hat einen eigenen Satz Felder. */
export function TeamWechsel({
  quelle,
  aktiv,
  onWechsel,
}: {
  quelle: TeamQuelle
  /** ID oder Slug des aktiven Teams; `null` = Persönlich. */
  aktiv: string | null
  onWechsel: (id: string | null, nurLesen: boolean) => void
}) {
  const [zeilen, setZeilen] = useState<TeamZeile[] | null>(null)
  const [aktuell, setAktuell] = useState<string | null>(null)
  const [fehler, setFehler] = useState<string | null>(null)

  useEffect(() => {
    let ok = true
    ;(async () => {
      const ws = await quelle.workspaces()
      const { persoenlich, teams } = sortiert(ws)
      const alle = [persoenlich, ...teams]
      const felder = await Promise.all(alle.map((w) => quelle.fields(w && w.kind === 'team' ? w.id : null)))
      if (!ok) return
      setZeilen(alle.map((w, i) => zeileVon(w, felder[i])))
      setAktuell(aktiveId(ws, aktiv))
    })().catch((e: unknown) => ok && setFehler(e instanceof Error ? e.message : String(e)))
    return () => {
      ok = false
    }
  }, [quelle, aktiv])

  if (fehler) return <p role="alert">{text('teams.loadFailed', { reason: fehler })}</p>
  if (!zeilen) return <p>{text('teams.loading')}</p>

  return (
    <div className="neu-teams">
      <ul role="radiogroup" aria-label={text('teams.switchTo')}>
        {zeilen.map((z) => (
          <li key={z.id ?? 'persoenlich'}>
            <button
              type="button"
              role="radio"
              aria-checked={z.id === aktuell}
              onClick={() => onWechsel(z.id, z.nurLesen)}
            >
              <strong>{z.name ?? text('teams.personal')}</strong>
              <span>
                {z.felder === 1 ? text('teams.fields1') : text('teams.fields', { n: z.felder })}
                {', '}
                {z.eintraege === 1 ? text('teams.entries1') : text('teams.entries', { n: z.eintraege })}
                {z.neu > 0 ? `, ${text('teams.new', { n: z.neu })}` : ''}
              </span>
              {z.id !== null && <em>{text(`teams.role.${z.role}`)}</em>}
              {z.id === aktuell && <b>{text('teams.active')}</b>}
              {z.nurLesen && <small>{text('teams.guestHint')}</small>}
              {z.startfelder && <small>{text('teams.startFields')}</small>}
            </button>
          </li>
        ))}
      </ul>
      {zeilen.length === 1 && <p>{text('teams.none')}</p>}
    </div>
  )
}
