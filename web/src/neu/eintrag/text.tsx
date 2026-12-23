// Eintragstext (Markdown, soweit die Oberfläche ihn braucht): Absätze, nummerierte Schritte,
// Überschriften, Listen, **fett**, *kursiv*, ++unterstrichen++, `Befehle` (Tipp kopiert) und [[Verbindungen]] zu anderen Einträgen.
// Die Regeln stehen in auszeichnung.ts.
import { Fragment, useState, type CSSProperties, type ReactNode } from 'react'
import type { EntryLink } from '../api-typen.ts'
import { text as t } from '../texte/index.ts'
import { blocksOf, plain, spansOf, type Span } from './auszeichnung.ts'

export interface TextContext {
  links: EntryLink[]
  /** Feld, in dem der Eintrag liegt; Verbindungen dorthin sind unterstrichen, andere farbig. */
  field: string | null
  styleOf: (field: string) => CSSProperties | undefined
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
      // Steht über dem Befehl, damit sich nichts verschiebt.
      data-done={done ? t('suche.copied') : undefined}
      onClick={async () => {
        if (!(await copyText(value))) return
        setDone(true)
        setTimeout(() => setDone(false), 900)
      }}
    >
      {value}
      <span className="nur-lesen" role="status">
        {done ? t('suche.copied') : ''}
      </span>
    </button>
  )
}

function Spans({ spans, ctx }: { spans: Span[]; ctx: TextContext }): ReactNode {
  return spans.map((span, i) => {
    switch (span.kind) {
      case 'bold':
        return <b key={i}><Spans spans={span.children} ctx={ctx} /></b>
      case 'italic':
        return <em key={i}><Spans spans={span.children} ctx={ctx} /></em>
      case 'underline':
        return <u key={i}><Spans spans={span.children} ctx={ctx} /></u>
      case 'code':
        return <Command key={i} value={span.text} />
      case 'link': {
        const link = ctx.links.find((l) => l.title.toLowerCase() === span.name.toLowerCase())
        if (!link) return <Fragment key={i}>{span.name}</Fragment>
        const same = link.field === ctx.field
        const style = !same && link.field ? ctx.styleOf(link.field) : undefined
        return (
          <button key={i} type="button" className={`verweis${style ? '' : ' hier'}`} style={style} onClick={() => ctx.onLink(link)}>
            {span.name}
          </button>
        )
      }
      default:
        return <Fragment key={i}>{span.text}</Fragment>
    }
  })
}

export function Inline({ source, ctx }: { source: string; ctx: TextContext }): ReactNode {
  return <Spans spans={spansOf(source)} ctx={ctx} />
}

/** Überschriften, Listen, Schritte und Absätze; der erste Absatz ist die Einleitung. */
export function Body({ source, ctx }: { source: string; ctx: TextContext }) {
  let leadDone = false
  return (
    <>
      {blocksOf(source).map((block, n) => {
        switch (block.kind) {
          case 'heading':
            return block.level === 1 ? (
              <h2 className="ueberschrift" key={n}><Inline source={block.text} ctx={ctx} /></h2>
            ) : (
              <h3 className="unterueberschrift" key={n}><Inline source={block.text} ctx={ctx} /></h3>
            )
          case 'bullets':
            return (
              <ul className="liste" key={n}>
                {block.items.map((item, i) => (
                  <li key={i}><Inline source={item} ctx={ctx} /></li>
                ))}
              </ul>
            )
          case 'steps':
            return (
              <ol className="schritte" key={n}>
                {block.items.map((item, i) => (
                  <li key={i}>
                    <b>{i + 1}</b>
                    <span><Inline source={item} ctx={ctx} /></span>
                  </li>
                ))}
              </ol>
            )
          default: {
            const lead = !leadDone
            leadDone = true
            return (
              <p className={lead ? 'lead' : undefined} key={n}>
                <Inline source={block.text} ctx={ctx} />
              </p>
            )
          }
        }
      })}
    </>
  )
}

export { plain }
