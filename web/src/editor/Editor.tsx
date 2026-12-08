// CodeMirror 6 mit Markdown und `[[`-Autovervollständigung (Spec §14). Per import() nachgeladen.
import { useEffect, useRef } from 'react'
import { Compartment, EditorState } from '@codemirror/state'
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
import { useSettings } from '../settings.tsx'

const highlight = HighlightStyle.define([
  { tag: t.heading1, fontSize: '1.5em', fontWeight: '700', color: 'var(--pink)' },
  { tag: t.heading2, fontSize: '1.3em', fontWeight: '650', color: 'var(--pink)' },
  { tag: [t.heading3, t.heading4, t.heading5, t.heading6], fontWeight: '600', color: 'color-mix(in srgb, var(--pink) 65%, var(--pink-soft))' },
  { tag: t.strong, fontWeight: '700' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: [t.link, t.url], color: '#8fc8ff' },
  { tag: t.monospace, fontFamily: 'var(--font-mono, ui-monospace, monospace)', color: '#ffd9a8' },
  { tag: t.quote, color: 'var(--muted)', fontStyle: 'italic' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--muted)' },
  { tag: t.list, color: 'var(--pink-soft)' },
])

const theme = EditorView.theme(
  {
    '&': { height: '100%', backgroundColor: 'transparent' },
    '.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.6' },
    '.cm-content': { padding: '1rem 0', caretColor: 'var(--pink)', maxWidth: '52rem' },
    '&.cm-focused': { outline: 'none' },
    '.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--text) 4%, transparent)' },
    '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': {
      backgroundColor: 'color-mix(in srgb, var(--pink) 27%, transparent) !important',
    },
    '.cm-cursor': { borderLeftColor: 'var(--pink)' },
    '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'inherit' },
    '.cm-tooltip': { backgroundColor: 'var(--bg-2)', border: '1px solid var(--line)', color: 'var(--text)' },
    '.cm-tooltip-autocomplete ul li[aria-selected]': {
      backgroundColor: 'color-mix(in srgb, var(--pink) 33%, transparent)',
      color: 'var(--text)',
    },
    '.cm-completionDetail': { color: 'var(--muted)', marginLeft: '0.6em', fontStyle: 'normal' },
    '.cm-placeholder': { color: 'var(--muted)' },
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
  const { values } = useSettings()
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  const wrapComp = useRef(new Compartment())
  const sizeComp = useRef(new Compartment())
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
          wrapComp.current.of(values.editor.line_wrap ? EditorView.lineWrapping : []),
          sizeComp.current.of(EditorView.theme({ '&': { fontSize: `${values.editor.font_size}px` } })),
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
    viewRef.current = view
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
      viewRef.current = null
      view.destroy()
    }
    // Nur beim Mount: spätere Updates kommen über Compartments bzw. aus dem Editor selbst.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    viewRef.current?.dispatch({
      effects: [
        wrapComp.current.reconfigure(values.editor.line_wrap ? EditorView.lineWrapping : []),
        sizeComp.current.reconfigure(EditorView.theme({ '&': { fontSize: `${values.editor.font_size}px` } })),
      ],
    })
  }, [values.editor.line_wrap, values.editor.font_size])

  return <div className="editor" ref={host} />
}
