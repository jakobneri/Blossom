import type { CodeGraphEdge, CodeGraphNode, CodeGraphView } from '../../api.ts'
import type { Bezug, CodeAnsicht, CodeDetail, Kante, Reichweite, Stelle } from './typen.ts'

const MAX_AUFRUFER_FUER_REICHWEITE = 60

/** Ordnet die Beziehungsnamen des Code-Graphen den vier Arten der Oberfläche zu. */
export function bezugVon(relation: string): Bezug {
  const r = relation.toLowerCase()
  if (r === 'calls' || r === 'call') return 'ruft'
  if (r.startsWith('import')) return 'importiert'
  if (r === 'contains' || r === 'method' || r === 'defines' || r === 'member_of') return 'enthaelt'
  return 'nutzt'
}

function zeileVon(ort: string | null | undefined): number | null {
  const m = ort?.match(/\d+/)
  return m ? Number(m[0]) : null
}

export function stelleVon(n: CodeGraphNode): Stelle {
  return {
    key: n.id,
    name: n.label,
    kind: n.kind,
    datei: n.source_file ?? null,
    zeile: n.kind === 'file' ? null : zeileVon(n.source_location),
    grad: n.degree,
    // Kommt mit Server-Paket S1b; bis dahin fehlend.
    signatur: null,
    doku: null,
  }
}

export function kanteVon(e: CodeGraphEdge): Kante {
  return { von: e.src, nach: e.dst, bezug: bezugVon(e.relation), confidence: e.confidence }
}

export function ansichtVon(v: CodeGraphView): CodeAnsicht {
  return {
    graphId: v.graph.id,
    name: v.graph.name,
    commit: v.graph.built_at_commit ?? null,
    stellen: v.nodes.map(stelleVon),
    kanten: v.edges.map(kanteVon),
  }
}

export const istTest = (s: Stelle) => !!s.datei && /(^|\/)(tests?|__tests__)\/|\.(test|spec)\.|_test\./.test(s.datei)

/** Sortierung: Repo vor außen, Nicht-Tests vor Tests, dann nach Datei und Zeile. */
function reihenfolge(a: Stelle, b: Stelle): number {
  return (
    Number(istTest(a)) - Number(istTest(b)) ||
    Number(a.datei === null) - Number(b.datei === null) ||
    (a.datei ?? '').localeCompare(b.datei ?? '') ||
    (a.zeile ?? 0) - (b.zeile ?? 0)
  )
}

/** Alles zu einer Stelle: wer sie aufruft, was sie aufruft, was darin liegt. */
export function detailVon(a: CodeAnsicht, key: string): CodeDetail | null {
  const nachKey = new Map(a.stellen.map((s) => [s.key, s]))
  const stelle = nachKey.get(key)
  if (!stelle) return null
  const hole = (k: string) => nachKey.get(k)
  const liste = (keys: Iterable<string>) =>
    [...new Set(keys)].map(hole).filter((s): s is Stelle => !!s && s.key !== key).sort(reihenfolge)

  const ein = a.kanten.filter((k) => k.nach === key)
  const aus = a.kanten.filter((k) => k.von === key)
  const von = (l: Kante[], b: Bezug) => liste(l.filter((k) => k.bezug === b).map((k) => k.von))
  const nach = (l: Kante[], b: Bezug) => liste(l.filter((k) => k.bezug === b).map((k) => k.nach))

  const kinder = nach(aus, 'enthaelt')
  const elternKey = a.kanten.find((k) => k.bezug === 'enthaelt' && k.nach === key)?.von
  const eltern = elternKey ? (hole(elternKey) ?? null) : null

  return {
    stelle,
    aufrufer: von(ein, 'ruft'),
    verwendungen: von(ein, 'nutzt'),
    importiertVon: von(ein, 'importiert'),
    ruftAuf: nach(aus, 'ruft'),
    benutzt: nach(aus, 'nutzt'),
    importiert: nach(aus, 'importiert'),
    kinder,
    eltern,
    reichweite: stelle.kind === 'file' ? null : reichweiteVon(a, key, kinder.map((k) => k.key)),
  }
}

/** Mindestens so viele Stellen hängen in zwei Schritten an `key` (und seinen Kindern). */
export function reichweiteVon(a: CodeAnsicht, key: string, kinder: string[] = []): Reichweite {
  const nachKey = new Map(a.stellen.map((s) => [s.key, s]))
  const aufrufer = new Map<string, string[]>()
  for (const k of a.kanten) {
    if (k.bezug !== 'ruft' && k.bezug !== 'nutzt') continue
    const l = aufrufer.get(k.nach)
    if (l) l.push(k.von)
    else aufrufer.set(k.nach, [k.von])
  }
  const gesehen = new Set([key])
  let kreis = [key, ...kinder]
  let direkt = 0
  const alle: Stelle[] = []
  for (let schritt = 0; schritt < 2; schritt++) {
    const naechster: string[] = []
    for (const k of kreis) {
      const l = aufrufer.get(k) ?? []
      if (l.length >= MAX_AUFRUFER_FUER_REICHWEITE) continue
      for (const v of l) {
        const s = nachKey.get(v)
        if (gesehen.has(v) || !s || s.datei === null) continue
        gesehen.add(v)
        naechster.push(v)
        alle.push(s)
      }
    }
    if (schritt === 0) direkt = naechster.length
    kreis = naechster
  }
  return { direkt, stellen: alle.length, dateien: new Set(alle.map((s) => s.datei)).size }
}

/** Trefferliste für eine Suche: nach Name, dann Verbindungen. Dateien zuletzt. */
export function stellenSuchen(a: CodeAnsicht, frage: string, max = 60): Stelle[] {
  const q = frage.trim().toLowerCase()
  if (!q) return []
  const wert = (s: Stelle) => {
    const n = s.name.toLowerCase()
    const treffer = n === q ? 3 : n.startsWith(q) ? 2 : n.includes(q) ? 1 : (s.datei ?? '').toLowerCase().includes(q) ? 0.5 : 0
    return treffer ? treffer * 1000 + Math.min(s.grad, 999) - (s.kind === 'file' ? 0.5 : 0) : 0
  }
  return a.stellen
    .map((s) => [s, wert(s)] as const)
    .filter(([, w]) => w > 0)
    .sort((x, y) => y[1] - x[1])
    .slice(0, max)
    .map(([s]) => s)
}

/** Gekürzter Pfad für die Anzeige: `crates/store/src/db.rs` wird `store/db.rs`. */
export function kurzPfad(p: string): string {
  return p.replace(/^crates\//, '').replace('/src/', '/')
}
