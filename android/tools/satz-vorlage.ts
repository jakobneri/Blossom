// Schreibt die Vorlagen für SatzTest.kt und SucheTest.kt: denselben Satz, den das Web für Startseite, Fächer
// und Treffer berechnet. Nach Änderungen an web/src/neu/felder neu erzeugen:
//   node android/tools/satz-vorlage.ts > android/app/src/test/resources/satz.json
//   node android/tools/satz-vorlage.ts suche > android/app/src/test/resources/suche.json
import { readFileSync } from 'node:fs'
import type { FieldSearch } from '../../web/src/neu/api-typen.ts'
import { fitStart } from '../../web/src/neu/felder/anfang.ts'
import * as e from '../../web/src/neu/felder/engine.ts'
import { fitFanName, pageHeading } from '../../web/src/neu/felder/faecher.ts'
import { flowMargins, type Block } from '../../web/src/neu/felder/fluss.ts'
import type { Measure } from '../../web/src/neu/felder/satz.ts'
import { barSize, searchLayout } from '../../web/src/neu/felder/suche.ts'
import { fitHits, hitsOf } from '../../web/src/neu/felder/treffer.ts'

/** Feste Breiten statt Schriften, in SatzTest.kt genauso. */
const measure: Measure = {
  name: (t) => t.length * 52,
  body: (t, bold) => t.length * (bold ? 55 : 50),
  bearings: () => ({ left: 8, right: 2 }),
}
const NAMES = ['Reisen', 'Garten', 'Server', 'Küche', 'Musik', 'Lesen', 'Sport', 'Fotos', 'Werkstatt', 'Familie', 'Sprachen', 'Finanzen']
const SIZES = [
  { width: 390, height: 844 },
  { width: 320, height: 568 },
  { width: 844, height: 390 },
  { width: 1280, height: 800 },
]

const round = (v: number) => Math.round(v * 1000) / 1000
const name = (n: { x: number; y: number; fs: number } | null | undefined) => (n ? [n.x, n.y, n.fs].map(round) : null)
const rows = (b: Block | null) =>
  (b?.rows ?? []).map((r) => ({ x: round(r.x), y: round(r.y), right: r.right, cut: r.cut, fs: round(r.p.fs), text: r.words.map((w) => w.t + (w.after ?? '')).join(' ') }))

const cases = SIZES.flatMap((size) =>
  [1, 5, 8, 12].map((count) => {
    const compact = e.isCompact(size)
    const scale = e.scaleOf(size)
    const weights = Array.from({ length: count }, (_, i) => ({ weight_day: 1 + (i % 3) * 0.4, weight_evening: 1, usage: 1 }))
    const start = e.startFrame(e.shares(weights, false, compact), size, 'right')
    const obstacles = [{ x: start.dot[0], y: start.dot[1], r: start.radius + (compact ? 8 : 18) * scale }]
    const biggest = (parts: e.Polygon[]) => parts.reduce((a, b) => (e.area(b) > e.area(a) ? b : a))
    const field = (i: number) => ({
      name: NAMES[i],
      fresh: i % 3,
      freshText: (n: number) => `${n} neu`,
      newest: [
        { title: 'Packliste für das Zelt', ref: { kind: 'note' as const, id: 'a' } },
        { title: 'Neue Fahrpläne ab Mai', ref: { kind: 'note' as const, id: 'b' } },
      ].slice(0, i % 3),
      topics: Array.from({ length: (i * 5) % 7 }, (_, k) => ({ id: `t${k}`, name: ['Italien', 'Bahnfahren', 'Alte Karten', 'Zelt', 'Fähren', 'Kosten'][k] })),
    })
    const place = (rough: boolean) =>
      e.wedges(start, size).map((parts, i) => {
        const block = fitStart(biggest(parts), field(i), { size, measure, compact, scale, textScale: scale, obstacles, rough })
        return { name: name(block?.name), rows: rows(block) }
      })
    const open = e.openFrame(0, count, size)
    return {
      width: size.width,
      height: size.height,
      count,
      start: place(false),
      rough: place(true),
      fan: e.wedges(open, size).map((parts, i) =>
        name(
          i === 0
            ? pageHeading(NAMES[0], false, size.width, { compact, scale, textScale: scale, measure }).name
            : fitFanName(biggest(parts), NAMES[i], { width: size.width, floor: size.height, measure, compact, scale, textScale: scale })?.name,
        ),
      ),
    }
  }),
)

// ---------- Suche ----------

const search = JSON.parse(readFileSync(new URL('../app/src/test/resources/suche-antwort.json', import.meta.url), 'utf8')) as FieldSearch
const found = SIZES.flatMap((size) =>
  ['plane', 'eine längere Suche, die am Handy über mehrere Zeilen läuft'].map((value) => {
    const compact = e.isCompact(size)
    const scale = e.scaleOf(size)
    const ids = ['reisen', 'garten', 'server', 'musik', 'lesen']
    const weights = ids.map((id) => {
      const share = search.groups.find((g) => g.field === id)?.share ?? 0
      return share ? 0.14 + 0.72 * share : 0.045
    })
    const lead = weights.indexOf(Math.max(...weights))
    // Ohne Knopf: `picking` lässt am Handy nur dessen Zeile weg.
    const box = barSize({ value, buttons: [], line: false, groups: 0, picking: compact }, size, compact, scale, measure)
    const { frame, bar, floor } = searchLayout(weights, lead, false, box, size, compact, scale)
    const air = (compact ? 12 : 34) * scale
    const rect = { x: bar.x - bar.w / 2 - air, y: bar.y - bar.h / 2 - air, w: bar.w + 2 * air, h: bar.h + 2 * air + (compact ? size.height : 0) }
    return {
      width: size.width,
      height: size.height,
      value,
      bar: [bar.x, bar.y, bar.w, bar.h, bar.r].map(round),
      bounds: frame.bounds.map(round),
      fields: ids.map((id, i) => {
        const from = ((frame.bounds[i] % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2)
        const spans = from < 1e-3 || from + frame.bounds[i + 1] - frame.bounds[i] >= Math.PI * 3
        const deep: e.Polygon | null = !compact && spans ? [[0, frame.dot[1]], [size.width, frame.dot[1]], [size.width, size.height], [0, size.height]] : null
        const block = fitHits(e.cutouts(frame.dot, size, frame.bounds[i], frame.bounds[i + 1]), deep, NAMES[i], hitsOf(search, id), i === lead, {
          size, measure, compact, scale, textScale: scale, obstacles: [rect], bar: rect, margins: flowMargins(compact, scale), floor,
        })
        return { name: name(block?.name), rows: rows(block) }
      }),
    }
  }),
)

console.log(JSON.stringify(process.argv[2] === 'suche' ? found : cases))
