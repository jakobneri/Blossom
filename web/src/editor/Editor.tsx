// CodeMirror 6 mit Markdown, Formatierungsbefehlen und `[[`-Autovervollständigung (Spec §14).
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
import { markdown, markdownLanguage } from '@codemirror/lang-markdown'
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
import { t as tr } from '../i18n.tsx'
import {
  continueListOnEnter,
  insertLink,
  runFormatCommand,
  toggleBold,
  toggleItalic,
  toggleTask,
  type FormatCommand,
} from './commands.ts'

const highlight = HighlightStyle.define([
  { tag: t.heading1, fontSize: '1.4em', fontWeight: '700', color: 'var(--focus)' },
  { tag: t.heading2, fontSize: '1.22em', fontWeight: '700', color: 'var(--focus)' },
  { tag: [t.heading3, t.heading4, t.heading5, t.heading6], fontWeight: '600', color: 'var(--accent-meta)' },
  { tag: t.strong, fontWeight: '700' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: [t.link, t.url], color: 'var(--accent-note)' },
  { tag: t.monospace, fontFamily: 'var(--font-mono, ui-monospace, monospace)', color: 'var(--accent-meta)' },
  { tag: t.quote, color: 'var(--ink-muted)', fontStyle: 'italic' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--ink-muted)' },
  { tag: t.list, color: 'var(--focus)' },
])

function makeTheme(dark: boolean) {
  return EditorView.theme(
    {
      '&': { height: '100%', backgroundColor: 'transparent' },
      '.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.6' },
      '.cm-content': { padding: '0.8rem 0 2rem', caretColor: 'var(--focus)', maxWidth: '52rem' },
      '&.cm-focused': { outline: 'none' },
      '.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--ink) 4%, transparent)' },
      '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': {
        backgroundColor: 'color-mix(in srgb, var(--focus) 27%, transparent) !important',
      },
      '.cm-cursor': { borderLeftColor: 'var(--focus)' },
      '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'inherit' },
      '.cm-tooltip': {
        backgroundColor: 'var(--raised)',
        border: '1px solid var(--border-hi)',
        color: 'var(--ink)',
        borderRadius: '0',
      },
      '.cm-tooltip-autocomplete ul li[aria-selected]': {
        backgroundColor: 'var(--focus-bg)',
        color: 'var(--ink)',
      },
      '.cm-completionDetail': { color: 'var(--ink-muted)', marginLeft: '0.6em', fontStyle: 'normal' },
      '.cm-placeholder': { color: 'var(--ink-muted)' },
    },
    { dark },
  )
}

const darkTheme = makeTheme(true)
const lightTheme = makeTheme(false)

/** `[[` + Suchbegriff → Notizen aus `/search` oder `/notes` (entprellt 200 ms), eingefügt als `[[Titel]]`. */
async function linkCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const m = ctx.matchBefore(/\[\[[^\]|#\n]*$/)
  if (!m) return null
  await new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, 200)
    ctx.addEventListener('abort', () => {
      clearTimeout(timer)
      resolve()
    })
  })
  if (ctx.aborted) return null

  const term = m.text.slice(2).trim()
  const notes = term
    ? (await api.search(term, 'notes', 12)).map((h) => ({ title: h.title, path: h.path ?? '' }))
    : (await api.notes({ limit: 12 })).map((n) => ({ title: n.title, path: n.path }))
  if (ctx.aborted) return null

  const closing = ctx.state.sliceDoc(ctx.pos, ctx.pos + 2) === ']]'
  return {
    from: m.from + 2,
    filter: false,
    options: notes.map((n) => ({
      label: n.title,
      detail: n.path,
      apply: closing ? n.title : `${n.title}]]`,
    })),
  }
}

function effectiveFontSize(configured: number): number {
  if (typeof window === 'undefined') return configured
  const coarse = typeof window.matchMedia === 'function' && window.matchMedia('(pointer: coarse)').matches
  if (coarse || window.innerWidth <= 820) return Math.max(16, configured)
  return configured
}

/** Von außen nutzbare Befehle, z. B. für Formatierungsleiste, Titel-Enter und Vorschläge. */
export interface EditorHandle {
  /** Hängt eine Zeile ans Ende an. */
  appendLine: (text: string) => void
  /** Setzt den Tastatur-Fokus in den Editor. */
  focus: () => void
  /** Führt einen Formatierungs- oder History-Befehl aus. */
  runCommand: (cmd: FormatCommand) => boolean
}

export default function Editor({
  initial,
  onChange,
  readOnly = false,
  handleRef,
  onReady,
}: {
  initial: string
  onChange: (text: string) => void
  readOnly?: boolean
  handleRef?: React.RefObject<EditorHandle | null>
  onReady?: () => void
}) {
  const { values, palette } = useSettings()
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  const wrapComp = useRef(new Compartment())
  const sizeComp = useRef(new Compartment())
  const themeComp = useRef(new Compartment())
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
          sizeComp.current.of(
            EditorView.theme({ '&': { fontSize: `${effectiveFontSize(values.editor.font_size)}px` } }),
          ),
          markdown({ base: markdownLanguage }),
          syntaxHighlighting(highlight),
          closeBrackets(),
          autocompletion({ override: [linkCompletions], activateOnTyping: true }),
          placeholder(tr('editor.placeholder')),
          keymap.of([
            { key: 'Mod-b', run: toggleBold, preventDefault: true },
            { key: 'Mod-i', run: toggleItalic, preventDefault: true },
            { key: 'Mod-k', run: insertLink, preventDefault: true },
            { key: 'Mod-Shift-x', run: toggleTask, preventDefault: true },
            { key: 'Enter', run: continueListOnEnter },
            ...closeBracketsKeymap,
            ...completionKeymap,
            ...defaultKeymap,
            ...historyKeymap,
            indentWithTab,
          ]),
          themeComp.current.of(palette.isLight ? lightTheme : darkTheme),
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
        focus: () => view.focus(),
        runCommand: (cmd) => {
          const ok = runFormatCommand(view, cmd)
          view.focus()
          return ok
        },
      }
    }
    onReady?.()
    return () => {
      if (handleRef) handleRef.current = null
      viewRef.current = null
      view.destroy()
    }
    // Nur beim Mount: spätere Updates kommen über Compartments bzw. aus dem Editor selbst.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const updateSize = () => {
      viewRef.current?.dispatch({
        effects: [
          wrapComp.current.reconfigure(values.editor.line_wrap ? EditorView.lineWrapping : []),
          sizeComp.current.reconfigure(
            EditorView.theme({ '&': { fontSize: `${effectiveFontSize(values.editor.font_size)}px` } }),
          ),
          themeComp.current.reconfigure(palette.isLight ? lightTheme : darkTheme),
        ],
      })
    }
    updateSize()
    addEventListener('resize', updateSize)
    return () => removeEventListener('resize', updateSize)
  }, [values.editor.line_wrap, values.editor.font_size, palette.isLight])

  return <div className="editor" ref={host} />
}
