import { indentLess, indentMore, redo, undo } from '@codemirror/commands'
import type { EditorView } from '@codemirror/view'

export type FormatCommand =
  | 'bold'
  | 'italic'
  | 'link'
  | 'list'
  | 'task'
  | 'heading'
  | 'indent'
  | 'outdent'
  | 'undo'
  | 'redo'

function toggleWrap(view: EditorView, marker: string, placeholderText: string): boolean {
  const { state } = view
  const sel = state.selection.main
  const len = marker.length

  if (sel.empty) {
    const before = state.sliceDoc(Math.max(0, sel.from - len), sel.from)
    const after = state.sliceDoc(sel.to, Math.min(state.doc.length, sel.to + len))
    if (before === marker && after === marker) {
      view.dispatch({
        changes: [
          { from: sel.from - len, to: sel.from, insert: '' },
          { from: sel.to, to: sel.to + len, insert: '' },
        ],
        selection: { anchor: sel.from - len },
      })
      return true
    }
    const insert = `${marker}${placeholderText}${marker}`
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert },
      selection: { anchor: sel.from + len, head: sel.from + len + placeholderText.length },
    })
    return true
  }

  const selectedText = state.sliceDoc(sel.from, sel.to)
  const outerBefore = state.sliceDoc(Math.max(0, sel.from - len), sel.from)
  const outerAfter = state.sliceDoc(sel.to, Math.min(state.doc.length, sel.to + len))

  if (selectedText.startsWith(marker) && selectedText.endsWith(marker) && selectedText.length >= len * 2) {
    const inner = selectedText.slice(len, -len)
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: inner },
      selection: { anchor: sel.from, head: sel.from + inner.length },
    })
    return true
  }

  if (outerBefore === marker && outerAfter === marker) {
    view.dispatch({
      changes: [
        { from: sel.from - len, to: sel.from, insert: '' },
        { from: sel.to, to: sel.to + len, insert: '' },
      ],
      selection: { anchor: sel.from - len, head: sel.to - len },
    })
    return true
  }

  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert: `${marker}${selectedText}${marker}` },
    selection: { anchor: sel.from + len, head: sel.to + len },
  })
  return true
}

export function toggleBold(view: EditorView): boolean {
  return toggleWrap(view, '**', 'Text')
}

export function toggleItalic(view: EditorView): boolean {
  return toggleWrap(view, '*', 'Text')
}

export function insertLink(view: EditorView): boolean {
  const { state } = view
  const sel = state.selection.main
  const selected = state.sliceDoc(sel.from, sel.to)
  if (!selected) {
    const insert = '[Link](https://)'
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert },
      selection: { anchor: sel.from + 1, head: sel.from + 5 },
    })
    return true
  }
  if (/^https?:\/\//i.test(selected.trim())) {
    const insert = `[Titel](${selected.trim()})`
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert },
      selection: { anchor: sel.from + 1, head: sel.from + 6 },
    })
    return true
  }
  const insert = `[${selected}](url)`
  const urlStart = sel.from + selected.length + 3
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert },
    selection: { anchor: urlStart, head: urlStart + 3 },
  })
  return true
}

function selectedLineRange(view: EditorView) {
  const { state } = view
  const { from, to } = state.selection.main
  const startLine = state.doc.lineAt(from)
  const endPos = to > from && state.doc.lineAt(to).from === to ? to - 1 : to
  const endLine = state.doc.lineAt(endPos)
  const lines = []
  for (let n = startLine.number; n <= endLine.number; n++) {
    lines.push(state.doc.line(n))
  }
  return lines
}

export function toggleBulletList(view: EditorView): boolean {
  const lines = selectedLineRange(view)
  const allBullets = lines.every((l) => /^\s*[-*+]\s+/.test(l.text))
  const changes = lines.map((l) => {
    if (allBullets) {
      const m = l.text.match(/^(\s*)[-*+]\s+/)
      return { from: l.from + (m?.[1].length ?? 0), to: l.from + (m?.[0].length ?? 0), insert: '' }
    }
    const indent = l.text.match(/^\s*/)?.[0] ?? ''
    if (/^\s*[-*+]\s+/.test(l.text)) return { from: l.from, to: l.from, insert: '' }
    return { from: l.from + indent.length, to: l.from + indent.length, insert: '- ' }
  })
  view.dispatch({ changes })
  return true
}

export function toggleTask(view: EditorView): boolean {
  const lines = selectedLineRange(view)
  const changes = lines.map((l) => {
    const taskMatch = l.text.match(/^(\s*[-*+]\s+\[)([ xX])(\]\s*)/)
    if (taskMatch) {
      const nextMark = taskMatch[2] === ' ' ? 'x' : ' '
      const markPos = l.from + taskMatch[1].length
      return { from: markPos, to: markPos + 1, insert: nextMark }
    }
    const bulletMatch = l.text.match(/^(\s*[-*+]\s+)/)
    if (bulletMatch) {
      return { from: l.from + bulletMatch[1].length, to: l.from + bulletMatch[1].length, insert: '[ ] ' }
    }
    const indent = l.text.match(/^\s*/)?.[0] ?? ''
    return { from: l.from + indent.length, to: l.from + indent.length, insert: '- [ ] ' }
  })
  view.dispatch({ changes })
  return true
}

export function cycleHeading(view: EditorView): boolean {
  const lines = selectedLineRange(view)
  const changes = lines.map((l) => {
    const m = l.text.match(/^(#{1,6})\s+/)
    if (!m) {
      return { from: l.from, to: l.from, insert: '# ' }
    }
    const level = m[1].length
    if (level >= 3) {
      return { from: l.from, to: l.from + m[0].length, insert: '' }
    }
    return { from: l.from, to: l.from + m[1].length, insert: '#'.repeat(level + 1) }
  })
  view.dispatch({ changes })
  return true
}

/** Enter führt Listen (`- `, `* `, `1. `) und Aufgaben (`- [ ] `) fort; leere Listen-Zeile wird beendet. */
export function continueListOnEnter(view: EditorView): boolean {
  const { state } = view
  const sel = state.selection.main
  if (!sel.empty) return false
  const line = state.doc.lineAt(sel.from)
  const beforeCursor = line.text.slice(0, sel.from - line.from)

  // Aufgabe: `- [ ] ...` oder `- [x] ...`
  const taskMatch = beforeCursor.match(/^(\s*)([-*+])\s+\[[ xX]\]\s+(.*)$/)
  if (taskMatch) {
    const [, indent, bullet, rest] = taskMatch
    if (rest.trim() === '' && sel.from === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: '' } })
      return true
    }
    const prefix = `${indent}${bullet} [ ] `
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: `\n${prefix}` },
      selection: { anchor: sel.from + 1 + prefix.length },
    })
    return true
  }

  // Ungeordnete Liste: `- `, `* `, `+ `
  const bulletMatch = beforeCursor.match(/^(\s*)([-*+])\s+(.*)$/)
  if (bulletMatch) {
    const [, indent, bullet, rest] = bulletMatch
    if (rest.trim() === '' && sel.from === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: '' } })
      return true
    }
    const prefix = `${indent}${bullet} `
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: `\n${prefix}` },
      selection: { anchor: sel.from + 1 + prefix.length },
    })
    return true
  }

  // Nummerierte Liste: `1. `
  const orderedMatch = beforeCursor.match(/^(\s*)(\d+)([.)])\s+(.*)$/)
  if (orderedMatch) {
    const [, indent, numStr, sep, rest] = orderedMatch
    if (rest.trim() === '' && sel.from === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: '' } })
      return true
    }
    const prefix = `${indent}${Number(numStr) + 1}${sep} `
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: `\n${prefix}` },
      selection: { anchor: sel.from + 1 + prefix.length },
    })
    return true
  }

  return false
}

export function runFormatCommand(view: EditorView, cmd: FormatCommand): boolean {
  switch (cmd) {
    case 'bold':
      return toggleBold(view)
    case 'italic':
      return toggleItalic(view)
    case 'link':
      return insertLink(view)
    case 'list':
      return toggleBulletList(view)
    case 'task':
      return toggleTask(view)
    case 'heading':
      return cycleHeading(view)
    case 'indent':
      return indentMore(view)
    case 'outdent':
      return indentLess(view)
    case 'undo':
      return undo(view)
    case 'redo':
      return redo(view)
  }
}
