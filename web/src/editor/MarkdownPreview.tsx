import { Fragment, type ReactNode } from 'react'

function isSafeHref(raw: string): boolean {
  const trimmed = raw.trim()
  if (trimmed.startsWith('/') || trimmed.startsWith('#')) return true
  try {
    const u = new URL(trimmed)
    return u.protocol === 'http:' || u.protocol === 'https:' || u.protocol === 'mailto:'
  } catch {
    return false
  }
}

/** Inline-Tokenizer für Code, Wikilinks, Markdown-Links, Fett, Kursiv und Durchgestrichen. */
function renderInline(
  text: string,
  onWikilink: (target: string) => void,
  keyPrefix: string,
): ReactNode[] {
  const out: ReactNode[] = []
  const pattern =
    /(`[^`\n]+`|\[\[[^\]\n]+\]\]|\[[^\]\n]+\]\([^)\n]+\)|\*\*[^*\n]+\*\*|__[^_\n]+__|~~[^~\n]+~~|\*[^*\n]+\*|_[^_\n]+_)/g
  let last = 0
  let idx = 0

  for (const m of text.matchAll(pattern)) {
    const start = m.index ?? 0
    if (start > last) {
      out.push(text.slice(last, start))
    }
    const token = m[0]
    const k = `${keyPrefix}-${idx++}`

    if (token.startsWith('`')) {
      out.push(<code key={k}>{token.slice(1, -1)}</code>)
    } else if (token.startsWith('[[')) {
      const inner = token.slice(2, -2)
      const [rawTarget, alias] = inner.split('|')
      const target = (rawTarget ?? '').split('#')[0].trim()
      const label = (alias ?? rawTarget ?? '').trim()
      out.push(
        <button
          key={k}
          type="button"
          className="md-wikilink"
          onClick={() => onWikilink(target)}
        >
          {label || target}
        </button>,
      )
    } else if (token.startsWith('[')) {
      const closeBracket = token.indexOf('](')
      const label = token.slice(1, closeBracket)
      const href = token.slice(closeBracket + 2, -1)
      if (isSafeHref(href)) {
        out.push(
          <a key={k} href={href} target={href.startsWith('/') || href.startsWith('#') ? undefined : '_blank'} rel="noreferrer noopener">
            {renderInline(label, onWikilink, `${k}-l`)}
          </a>,
        )
      } else {
        out.push(token)
      }
    } else if (token.startsWith('**') || token.startsWith('__')) {
      out.push(<strong key={k}>{renderInline(token.slice(2, -2), onWikilink, `${k}-b`)}</strong>)
    } else if (token.startsWith('~~')) {
      out.push(<del key={k}>{renderInline(token.slice(2, -2), onWikilink, `${k}-s`)}</del>)
    } else if (token.startsWith('*') || token.startsWith('_')) {
      out.push(<em key={k}>{renderInline(token.slice(1, -1), onWikilink, `${k}-i`)}</em>)
    } else {
      out.push(token)
    }

    last = start + token.length
  }

  if (last < text.length) {
    out.push(text.slice(last))
  }
  return out
}

interface ListEntry {
  indent: number
  ordered: boolean
  taskChecked: boolean | null
  lineIndex: number
  text: string
}

function renderListBlock(
  entries: ListEntry[],
  onWikilink: (target: string) => void,
  onToggleTask?: (lineIndex: number) => void,
  keyPrefix = 'list',
): ReactNode {
  if (entries.length === 0) return null
  const ordered = entries[0].ordered
  const Tag = ordered ? 'ol' : 'ul'
  const hasTasks = entries.some((e) => e.taskChecked !== null)

  return (
    <Tag key={keyPrefix} className={hasTasks ? 'md-task-list' : undefined}>
      {entries.map((entry, idx) => (
        <li key={`${keyPrefix}-${idx}`} className={entry.taskChecked !== null ? 'md-task-item' : undefined}>
          {entry.taskChecked !== null && (
            <input
              type="checkbox"
              checked={entry.taskChecked}
              disabled={!onToggleTask}
              onChange={() => onToggleTask?.(entry.lineIndex)}
              aria-label={entry.text}
            />
          )}
          <span className={entry.taskChecked ? 'md-task-done' : undefined}>
            {renderInline(entry.text, onWikilink, `${keyPrefix}-i-${idx}`)}
          </span>
        </li>
      ))}
    </Tag>
  )
}

function isHorizontalRule(line: string): boolean {
  const m = line.match(/^\s*([-*_])(?:\s*\1){2,}\s*$/)
  return m !== null
}

export default function MarkdownPreview({
  markdown,
  onWikilink,
  onToggleTask,
}: {
  markdown: string
  onWikilink: (target: string) => void
  onToggleTask?: (lineIndex: number) => void
}) {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n')
  const blocks: ReactNode[] = []
  let i = 0

  while (i < lines.length) {
    const line = lines[i]

    // Leerzeilen überspringen
    if (!line.trim()) {
      i++
      continue
    }

    // Code-Block ```
    const fence = line.match(/^```(.*)$/)
    if (fence) {
      const lang = fence[1].trim()
      const codeLines: string[] = []
      i++
      while (i < lines.length && !lines[i].startsWith('```')) {
        codeLines.push(lines[i])
        i++
      }
      if (i < lines.length) i++
      blocks.push(
        <pre key={`code-${i}`} className="md-pre">
          <code data-lang={lang || undefined}>{codeLines.join('\n')}</code>
        </pre>,
      )
      continue
    }

    // Trennlinie
    if (isHorizontalRule(line)) {
      blocks.push(<hr key={`hr-${i}`} />)
      i++
      continue
    }

    // Überschrift
    const heading = line.match(/^(#{1,6})\s+(.*)$/)
    if (heading) {
      const level = heading[1].length
      const content = renderInline(heading[2], onWikilink, `h-${i}`)
      const key = `h-${i}`
      if (level === 1) blocks.push(<h1 key={key}>{content}</h1>)
      else if (level === 2) blocks.push(<h2 key={key}>{content}</h2>)
      else if (level === 3) blocks.push(<h3 key={key}>{content}</h3>)
      else if (level === 4) blocks.push(<h4 key={key}>{content}</h4>)
      else if (level === 5) blocks.push(<h5 key={key}>{content}</h5>)
      else blocks.push(<h6 key={key}>{content}</h6>)
      i++
      continue
    }

    // Zitat
    if (/^\s*>\s?/.test(line)) {
      const quoteLines: string[] = []
      const start = i
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        quoteLines.push(lines[i].replace(/^\s*>\s?/, ''))
        i++
      }
      blocks.push(
        <blockquote key={`q-${start}`} className="md-quote">
          {quoteLines.map((ql, idx) => (
            <Fragment key={idx}>
              {idx > 0 && <br />}
              {renderInline(ql, onWikilink, `q-${start}-${idx}`)}
            </Fragment>
          ))}
        </blockquote>,
      )
      continue
    }

    // Liste / Aufgabenliste
    const listMatch = (l: string): ListEntry | null => {
      const task = l.match(/^(\s*)([-*+])\s+\[([ xX])\]\s+(.*)$/)
      if (task) {
        return {
          indent: task[1].length,
          ordered: false,
          taskChecked: task[3].toLowerCase() === 'x',
          lineIndex: i,
          text: task[4],
        }
      }
      const ul = l.match(/^(\s*)[-*+]\s+(.*)$/)
      if (ul) {
        return { indent: ul[1].length, ordered: false, taskChecked: null, lineIndex: i, text: ul[2] }
      }
      const ol = l.match(/^(\s*)\d+[.)]\s+(.*)$/)
      if (ol) {
        return { indent: ol[1].length, ordered: true, taskChecked: null, lineIndex: i, text: ol[2] }
      }
      return null
    }

    const firstList = listMatch(line)
    if (firstList) {
      const entries: ListEntry[] = []
      const start = i
      while (i < lines.length) {
        const entry = listMatch(lines[i])
        if (!entry) break
        entries.push(entry)
        i++
      }
      blocks.push(renderListBlock(entries, onWikilink, onToggleTask, `list-${start}`))
      continue
    }

    // Absatz
    const paraLines: string[] = []
    const start = i
    while (
      i < lines.length &&
      lines[i].trim() &&
      !lines[i].startsWith('```') &&
      !/^(#{1,6})\s+/.test(lines[i]) &&
      !/^\s*>\s?/.test(lines[i]) &&
      !listMatch(lines[i]) &&
      !isHorizontalRule(lines[i])
    ) {
      paraLines.push(lines[i])
      i++
    }
    blocks.push(
      <p key={`p-${start}`}>
        {paraLines.map((pl, idx) => (
          <Fragment key={idx}>
            {idx > 0 && <br />}
            {renderInline(pl, onWikilink, `p-${start}-${idx}`)}
          </Fragment>
        ))}
      </p>,
    )
  }

  if (blocks.length === 0) {
    return (
      <div className="note-preview empty-preview">
        <p className="muted">Leere Notiz</p>
      </div>
    )
  }

  return <div className="note-preview">{blocks}</div>
}
