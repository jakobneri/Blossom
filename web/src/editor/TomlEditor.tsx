// TOML-Editor für `blossom.toml` über das vorhandene CodeMirror 6 (ohne neue Abhängigkeit).
import { useEffect, useRef } from 'react'
import { EditorState } from '@codemirror/state'
import { EditorView, drawSelection, highlightActiveLine, keymap } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from '@codemirror/language'
import { tags as t } from '@lezer/highlight'

const tomlLang = StreamLanguage.define<{ inString: string | null }>({
  startState: () => ({ inString: null }),
  token(stream, state) {
    if (state.inString) {
      while (!stream.eol()) {
        const ch = stream.next()
        if (ch === '\\' && state.inString === '"') {
          stream.next()
          continue
        }
        if (ch === state.inString) {
          state.inString = null
          break
        }
      }
      return 'string'
    }
    if (stream.eatSpace()) return null
    if (stream.match(/^#.*/)) return 'comment'
    if (stream.sol() && stream.match(/^\[+[^\]]*\]+/)) return 'heading'
    const ch = stream.peek()
    if (ch === '"' || ch === "'") {
      state.inString = stream.next() ?? null
      while (!stream.eol()) {
        const c = stream.next()
        if (c === '\\' && state.inString === '"') {
          stream.next()
          continue
        }
        if (c === state.inString) {
          state.inString = null
          break
        }
      }
      return 'string'
    }
    if (stream.match(/^(?:true|false)\b/)) return 'bool'
    if (stream.match(/^[+-]?\d+(?:\.\d+)?\b/)) return 'number'
    if (stream.match(/^[A-Za-z0-9_-]+(?=\s*=)/)) return 'propertyName'
    stream.next()
    return null
  },
})

const highlight = HighlightStyle.define([
  { tag: t.comment, color: 'var(--muted)', fontStyle: 'italic' },
  { tag: t.heading, color: 'var(--pink)', fontWeight: '600' },
  { tag: t.propertyName, color: 'var(--pink-soft)' },
  { tag: t.string, color: 'var(--ok)' },
  { tag: t.number, color: 'var(--warn)' },
  { tag: t.bool, color: '#8fc8ff' },
])

const theme = EditorView.theme(
  {
    '&': {
      fontSize: '0.88rem',
      fontFamily: 'var(--font-mono, ui-monospace, monospace)',
      backgroundColor: 'var(--bg)',
      border: '1px solid var(--line)',
      borderRadius: '8px',
      minHeight: '18rem',
      maxHeight: '32rem',
    },
    '.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.55', overflow: 'auto' },
    '.cm-content': { padding: '0.7rem 0.6rem', caretColor: 'var(--pink)' },
    '&.cm-focused': { outline: '2px solid color-mix(in srgb, var(--pink) 40%, transparent)', borderColor: 'var(--pink)' },
    '.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--text) 4%, transparent)' },
    '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': {
      backgroundColor: 'color-mix(in srgb, var(--pink) 27%, transparent) !important',
    },
    '.cm-cursor': { borderLeftColor: 'var(--pink)' },
  },
  { dark: true },
)

export default function TomlEditor({
  value,
  onChange,
}: {
  value: string
  onChange: (next: string) => void
}) {
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  const onChangeRef = useRef(onChange)

  useEffect(() => {
    onChangeRef.current = onChange
  }, [onChange])

  useEffect(() => {
    const view = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: value,
        extensions: [
          history(),
          drawSelection(),
          highlightActiveLine(),
          tomlLang,
          syntaxHighlighting(highlight),
          keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
          theme,
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onChangeRef.current(u.state.doc.toString())
          }),
        ],
      }),
    })
    viewRef.current = view
    return () => {
      viewRef.current = null
      view.destroy()
    }
    // Initialisierung nur beim Mount; externe Textwechsel werden unten eingespielt.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const view = viewRef.current
    if (!view) return
    const cur = view.state.doc.toString()
    if (cur !== value) {
      view.dispatch({ changes: { from: 0, to: cur.length, insert: value } })
    }
  }, [value])

  return <div className="toml-editor" ref={host} aria-label="TOML-Datei blossom.toml" />
}
