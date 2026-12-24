// Der Bereich, in dem man gerade arbeitet: Persönlich oder ein Team (auch auf einem verbundenen Server).
// Alle Inhalts-Anfragen gehen mit dem Header `X-Workspace` an diesen Bereich (docs/neu/vertrag.md).
import { useEffect, useSyncExternalStore } from 'react'

export interface Bereich {
  /** `null` = Persönlich; sonst Team-ID oder `remote:<verbindung>/<slug>` für ein Team auf einem verbundenen Server. */
  id: string | null
  name: string | null
  /** Gast, oder das Team ist nicht mehr bekannt: nur lesen. */
  nurLesen: boolean
}

export const PERSOENLICH: Bereich = { id: null, name: null, nurLesen: false }

const KEY = 'neu_bereich'

function laden(): Bereich {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<Bereich> | null
    if (raw && typeof raw.id === 'string') return { id: raw.id, name: raw.name ?? null, nurLesen: raw.nurLesen === true }
  } catch {
    // Kaputter Eintrag: wie Persönlich behandeln.
  }
  return PERSOENLICH
}

let aktuell: Bereich = laden()
const hoerer = new Set<() => void>()

export const bereich = () => aktuell

/** Setzt den Bereich; gleiche Werte ändern nichts. Gibt zurück, ob sich die Wahl (Team) geändert hat. */
export function setBereich(next: Bereich): boolean {
  const gewechselt = next.id !== aktuell.id
  if (!gewechselt && next.name === aktuell.name && next.nurLesen === aktuell.nurLesen) return false
  aktuell = next
  try {
    if (next.id === null) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, JSON.stringify(next))
  } catch {
    // Speicher gesperrt: der Bereich gilt dann nur für diese Sitzung.
  }
  hoerer.forEach((f) => f())
  return gewechselt
}

export function useBereich(): Bereich {
  return useSyncExternalStore(
    (f) => {
      hoerer.add(f)
      return () => hoerer.delete(f)
    },
    bereich,
  )
}

/** Inhalte, die zum gewählten Bereich gehören. Einstellungen, Zugänge, Teams und Einladungen gehören zum Nutzer. */
const INHALT = /^\/(entries|fields|topics|rules|search|notes|knowledge|code-graphs|threads|entities|graph|wege|maintenance)(\/|\?|$)/

/** Lesende Anfragen per POST, die auch Gäste stellen dürfen. */
const LESEND = /^\/entries\/(read|suggest)(\?|$)/

export function workspaceHeader(path: string): string | null {
  return aktuell.id !== null && INHALT.test(path) ? aktuell.id : null
}

/** Gäste dürfen in einem Team nichts ändern; die Anfrage geht gar nicht erst raus. */
export function verbotenFuerGast(method: string, path: string): boolean {
  return aktuell.nurLesen && aktuell.id !== null && method !== 'GET' && INHALT.test(path) && !LESEND.test(path)
}

// Offene Entwürfe (Text in der Leiste, Text im Editor): beim Wechsel fragen, damit nichts im falschen Bereich landet.
let offen = 0
export const entwuerfeOffen = () => offen > 0

export function useEntwurf(hat: boolean): void {
  useEffect(() => {
    if (!hat) return
    offen += 1
    return () => {
      offen -= 1
    }
  }, [hat])
}
