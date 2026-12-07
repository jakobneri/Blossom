// CodeMirror 6 mit Markdown und `[[`-Autovervollständigung (Spec §14). Per import() nachgeladen.
import { useEffect, useRef } from 'react'
import { EditorState } from '@codemirror/state'
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  keymap,
  placeholder,
} from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { markdown } from '@codemirror/lang-markdown'
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language'
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
  type CompletionContext,
  type CompletionResult,
} from '@codemirror/autocomplete'
import { tags as t } from '@lezer/highlight'
import { api } from '../api.ts'

const highlight = HighlightStyle.define([
  { tag: t.heading1, fontSize: '1.5em', fontWeight: '700', color: '#f28db2' },
  { tag: t.heading2, fontSize: '1.3em', fontWeight: '650', color: '#f28db2' },
  { tag: [t.heading3, t.heading4, t.heading5, t.heading6], fontWeight: '600', color: '#f5a9c6' },
  { tag: t.strong, fontWeight: '700' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: [t.link, t.url], color: '#8fc8ff' },
  { tag: t.monospace, fontFamily: 'ui-monospace, monospace', color: '#ffd9a8' },
  { tag: t.quote, color: '#b9bccb', fontStyle: 'italic' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: '#6f7387' },
  { tag: t.list, color: '#fbd3e0' },
])

const theme = EditorView.theme(
  {
    '&': { height: '100%', fontSize: '15px', backgroundColor: 'transparent' },
    '.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.6' },
    '.cm-content': { padding: '1rem 0', caretColor: '#f28db2', maxWidth: '52rem' },
    '&.cm-focused': { outline: 'none' },
    '.cm-activeLine': { backgroundColor: '#ffffff08' },
    '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': { backgroundColor: '#f28db244 !important' },
    '.cm-cursor': { borderLeftColor: '#f28db2' },
    '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'inherit' },
    '.cm-tooltip': { backgroundColor: '#1b1e2a', border: '1px solid #3a3f55', color: '#e8e9f0' },
    '.cm-tooltip-autocomplete ul li[aria-selected]': { backgroundColor: '#f28db255', color: '#fff' },
    '.cm-completionDetail': { color: '#9a9fb5', marginLeft: '0.6em', fontStyle: 'normal' },
    '.cm-placeholder': { color: '#6f7387' },
  },
  { dark: true },
)

/** `[[` + Suchbegriff → Notizen aus der Suche, eingefügt als `[[Ordner/Titel]]`. */
async function linkCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const m = ctx.matchBefore(/\[\[[^\]|#\n]*$/)
  if (!m) return null
  const term = m.text.slice(2).trim()
  const notes = term
    ? (await api.search(term, 'notes', 12)).map((h) => ({ title: h.title, path: h.path ?? '' }))
    : (await api.notes({ limit: 12 })).map((n) => ({ title: n.title, path: n.path }))
  const closing = ctx.state.sliceDoc(ctx.pos, ctx.pos + 2) === ']]'
  return {
    from: m.from + 2,
    filter: false,
    options: notes.map((n) => {
      const target = n.path.replace(/\.md$/, '')
      return {
        label: n.title,
        detail: n.path,
        apply: closing ? target : `${target}]]`,
      }
    }),
  }
}

/** Von außen nutzbare Befehle, z. B. für Link-Vorschläge. */
export interface EditorHandle {
  /** Hängt eine Zeile ans Ende an. */
  appendLine: (text: string) => void
}

export default function Editor({
  initial,
  onChange,
  readOnly = false,
  handleRef,
}: {
  initial: string
  onChange: (text: string) => void
  readOnly?: boolean
  handleRef?: React.RefObject<EditorHandle | null>
}) {
  const host = useRef<HTMLDivElement>(null)
  const changeRef = useRef(onChange)
  useEffect(() => {
    changeRef.current = onChange
  }, [onChange])

  useEffect(() => {
    const view = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: initial,
        extensions: [
          history(),
          drawSelection(),
          highlightActiveLine(),
          EditorView.lineWrapping,
          markdown(),
          syntaxHighlighting(highlight),
          closeBrackets(),
          autocompletion({ override: [linkCompletions], activateOnTyping: true }),
          placeholder('Schreib los … [[ verlinkt andere Notizen'),
          keymap.of([...closeBracketsKeymap, ...completionKeymap, ...defaultKeymap, ...historyKeymap, indentWithTab]),
          theme,
          EditorState.readOnly.of(readOnly),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) changeRef.current(u.state.doc.toString())
          }),
        ],
      }),
    })
    if (handleRef) {
      handleRef.current = {
        appendLine: (text) => {
          const doc = view.state.doc
          const sep = doc.length === 0 ? '' : doc.toString().endsWith('\n') ? '' : '\n'
          view.dispatch({ changes: { from: doc.length, insert: sep + text + '\n' } })
        },
      }
    }
    return () => {
      if (handleRef) handleRef.current = null
      view.destroy()
    }
    // Nur beim Mount: spätere Updates kommen aus dem Editor selbst.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return <div className="editor" ref={host} />
}
