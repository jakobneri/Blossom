// Eintragstext (Markdown, soweit die Oberfläche ihn braucht): Absätze, nummerierte Schritte,
// **fett**, `Befehle` (Tipp kopiert) und [[Verbindungen]] zu anderen Einträgen.
import { Fragment, useState, type ReactNode } from 'react'
import type { EntryLink } from '../api-typen.ts'
import { text as t } from '../texte/index.ts'

export interface TextContext {
  links: EntryLink[]
  /** Feld, in dem der Eintrag liegt; Verbindungen dorthin sind unterstrichen, andere farbig. */
  field: string | null
  colorOf: (field: string) => string | undefined
  onLink: (link: EntryLink) => void
}

export async function copyText(value: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(value)
    return true
  } catch {
    return false
  }
}

function Command({ value }: { value: string }) {
  const [done, setDone] = useState(false)
  return (
    <button
      type="button"
      className="befehl"
      onClick={async () => {
        if (await copyText(value)) {
          setDone(true)
          setTimeout(() => setDone(false), 1400)
        }
      }}
    >
      {value}
      <span className="kopiert" role="status">
        {done ? t('eintrag.copied') : ''}
      </span>
    </button>
  )
}

const TOKENS = /(\*\*[^*]+\*\*|`[^`]+`|\[\[[^\]]+\]\])/

export function Inline({ source, ctx }: { source: string; ctx: TextContext }): ReactNode {
  return source.split(TOKENS).map((part, i) => {
    if (part.startsWith('**') && part.length > 4) return <b key={i}>{part.slice(2, -2)}</b>
    if (part.startsWith('`') && part.length > 2) return <Command key={i} value={part.slice(1, -1)} />
    if (part.startsWith('[[')) {
      const name = part.slice(2, -2)
      const link = ctx.links.find((l) => l.title.toLowerCase() === name.toLowerCase())
      if (!link) return <Fragment key={i}>{name}</Fragment>
      const same = link.field === ctx.field
      const color = !same && link.field ? ctx.colorOf(link.field) : undefined
      return (
        <button key={i} type="button" className={`verweis${same ? ' hier' : ''}`} style={color ? { background: color } : undefined} onClick={() => ctx.onLink(link)}>
          {name}
        </button>
      )
    }
    return <Fragment key={i}>{part}</Fragment>
  })
}

/** Absätze und Schritte; der erste Absatz ist die Einleitung. */
export function Body({ source, ctx }: { source: string; ctx: TextContext }) {
  const blocks: ReactNode[] = []
  let steps: string[] = []
  let leadDone = false
  const flush = () => {
    if (!steps.length) return
    const items = steps
    steps = []
    blocks.push(
      <ol className="schritte" key={`o${blocks.length}`}>
        {items.map((s, i) => (
          <li key={i}>
            <b>{i + 1}</b>
            <span>
              <Inline source={s} ctx={ctx} />
            </span>
          </li>
        ))}
      </ol>,
    )
  }
  for (const line of source.split('\n')) {
    const step = /^\d+\.\s+(.*)$/.exec(line)
    if (step) {
      steps.push(step[1])
      continue
    }
    flush()
    if (!line.trim()) continue
    blocks.push(
      <p className={leadDone ? undefined : 'lead'} key={`p${blocks.length}`}>
        <Inline source={line} ctx={ctx} />
      </p>,
    )
    leadDone = true
  }
  flush()
  return <>{blocks}</>
}

/** Text ohne Auszeichnung, für Vorschauen. */
export const plain = (source: string) => source.replace(/\[\[([^\]]+)\]\]/g, '$1').replace(/[*`]/g, '')
