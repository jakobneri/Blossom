// Auszeichnung in Einträgen: Überschriften, Listen, fett, kursiv, unterstrichen. Dieselben Regeln gelten
// auf Android (android/.../Auszeichnung.kt). Unterstrichen gibt es in Markdown nicht, hier gilt ++Text++.

export type Block =
  | { kind: 'heading'; level: 1 | 2; text: string }
  | { kind: 'bullets'; items: string[] }
  | { kind: 'steps'; items: string[] }
  | { kind: 'paragraph'; text: string }

/** Zeilen zu Blöcken: `#` Überschrift, `##` und `###` Unterüberschrift, `- ` Liste, `1. ` Schritte, sonst Absatz. */
export function blocksOf(source: string): Block[] {
  const blocks: Block[] = []
  for (const line of source.split('\n')) {
    const heading = /^(#{1,3})\s+(.+?)\s*$/.exec(line)
    const bullet = /^[-*+]\s+(.*)$/.exec(line)
    const step = /^\d+\.\s+(.*)$/.exec(line)
    const last = blocks[blocks.length - 1]
    if (heading) blocks.push({ kind: 'heading', level: heading[1].length === 1 ? 1 : 2, text: heading[2] })
    else if (bullet) {
      if (last?.kind === 'bullets') last.items.push(bullet[1])
      else blocks.push({ kind: 'bullets', items: [bullet[1]] })
    } else if (step) {
      if (last?.kind === 'steps') last.items.push(step[1])
      else blocks.push({ kind: 'steps', items: [step[1]] })
    } else if (line.trim()) blocks.push({ kind: 'paragraph', text: line })
  }
  return blocks
}

export type Span =
  | { kind: 'text'; text: string }
  | { kind: 'bold' | 'italic' | 'underline'; children: Span[] }
  | { kind: 'code'; text: string }
  | { kind: 'link'; name: string }

const TOKENS = /(\*\*[^*]+\*\*|\+\+[^+]+\+\+|\*[^*\s][^*]*\*|`[^`]+`|\[\[[^\]]+\]\])/

/** Eine Zeile in Abschnitte; fett, kursiv und unterstrichen dürfen ineinander stehen, wenn die Zeichen sich nicht stören. */
export function spansOf(source: string): Span[] {
  return source.split(TOKENS).filter((p) => p !== '').map((part): Span => {
    if (part.startsWith('**') && part.length > 4) return { kind: 'bold', children: spansOf(part.slice(2, -2)) }
    if (part.startsWith('++') && part.length > 4) return { kind: 'underline', children: spansOf(part.slice(2, -2)) }
    if (part.startsWith('*') && part.length > 2 && part.endsWith('*')) return { kind: 'italic', children: spansOf(part.slice(1, -1)) }
    if (part.startsWith('`') && part.length > 2) return { kind: 'code', text: part.slice(1, -1) }
    if (part.startsWith('[[')) return { kind: 'link', name: part.slice(2, -2) }
    return { kind: 'text', text: part }
  })
}

/** Text ohne Auszeichnung, für Vorschauen. */
export const plain = (source: string) =>
  source
    .replace(/^#{1,3}\s+/gm, '')
    .replace(/^[-*+]\s+/gm, '')
    .replace(/\[\[([^\]]+)\]\]/g, '$1')
    .replace(/\+\+|[*`]/g, '')

export interface Edit {
  value: string
  start: number
  end: number
}

/** Die Auswahl in [mark] einfassen; steht sie schon darin, fällt die Auszeichnung weg. Ohne Auswahl bleibt der Cursor dazwischen. */
export function wrapSelection(value: string, start: number, end: number, mark: string): Edit {
  const before = value.slice(0, start)
  const picked = value.slice(start, end)
  const after = value.slice(end)
  if (before.endsWith(mark) && after.startsWith(mark)) {
    return { value: before.slice(0, -mark.length) + picked + after.slice(mark.length), start: start - mark.length, end: end - mark.length }
  }
  return { value: before + mark + picked + mark + after, start: start + mark.length, end: end + mark.length }
}

/** Vor jede Zeile der Auswahl [prefix] setzen; trägt schon jede Zeile ihn, wird er entfernt. [prefix] `1. ` zählt hoch. */
export function prefixLines(value: string, start: number, end: number, prefix: string): Edit {
  const from = value.lastIndexOf('\n', start - 1) + 1
  const stop = value.indexOf('\n', end)
  const to = stop < 0 ? value.length : stop
  const lines = value.slice(from, to).split('\n')
  const numbered = prefix === '1. '
  const has = (l: string) => (numbered ? /^\d+\.\s/.test(l) : l.startsWith(prefix))
  const strip = (l: string) => (numbered ? l.replace(/^\d+\.\s/, '') : l.slice(prefix.length))
  const off = lines.every(has)
  const next = lines.map((l, i) => (off ? strip(l) : (numbered ? `${i + 1}. ` : prefix) + l.replace(/^(#{1,3}\s+|[-*+]\s+|\d+\.\s+)/, '')))
  const text = next.join('\n')
  return { value: value.slice(0, from) + text + value.slice(to), start: from, end: from + text.length }
}
