// Einstellungen laden und speichern (`GET`/`PATCH /settings`, docs/neu/konfiguration.md).
import { useCallback, useEffect, useRef, useState } from 'react'
import type { ApiErrorBody, FieldConfig, SettingsHint, UiConfig } from '../api-typen.ts'
import { ApiError, request } from '../kern/api.ts'
import { DEFAULT_UI, PALETTE, readUi } from '../kern/standard.ts'

export interface Editor {
  font_size: number
  line_wrap: boolean
  autosave_ms: number
}

export const DEFAULT_EDITOR: Editor = { font_size: 15, line_wrap: true, autosave_ms: 800 }

export interface Loaded {
  version: number
  toml: string
  ui: UiConfig
  editor: Editor
  hints: SettingsHint[]
  warnings: string[]
  changed: string[]
}

interface Raw {
  version: number
  toml?: string
  values: unknown
  changed?: string[]
  warnings?: string[]
  hints?: SettingsHint[]
}

interface Patch {
  version?: number
  set?: Record<string, unknown>
  reset?: string[]
  toml?: string
}

export interface Backend {
  load(): Promise<Raw>
  patch(body: Patch): Promise<Raw>
}

type Tree = { [key: string]: unknown }
const isTree = (v: unknown): v is Tree => typeof v === 'object' && v !== null && !Array.isArray(v)

export function fromRaw(raw: Raw): Loaded {
  const values = isTree(raw.values) ? raw.values : {}
  const editor = { ...DEFAULT_EDITOR, ...(isTree(values.editor) ? (values.editor as Partial<Editor>) : {}) }
  return {
    version: raw.version,
    toml: raw.toml ?? '',
    ui: readUi(values),
    editor,
    hints: raw.hints ?? [],
    warnings: raw.warnings ?? [],
    changed: raw.changed ?? [],
  }
}

/** Setzt `ui.motion.open.curve` oder `ui.fields.<id>.<name>` in einer Kopie. */
export function setValue<T>(tree: T, key: string, value: unknown): T {
  const copy = structuredClone(tree) as unknown as Tree
  const path = key.split('.')
  let node: unknown = copy
  for (let i = 0; i < path.length - 1; i++) {
    const part = path[i]
    if (Array.isArray(node)) node = node.find((x: Tree) => x.id === part)
    else if (isTree(node)) node = node[part]
    if (node === undefined) return tree
  }
  const last = path[path.length - 1]
  if (isTree(node)) node[last] = value
  return copy as unknown as T
}

export function valueOf(tree: unknown, key: string): unknown {
  let node: unknown = tree
  for (const part of key.split('.')) {
    if (Array.isArray(node)) node = node.find((x: Tree) => x.id === part)
    else if (isTree(node)) node = node[part]
    else return undefined
  }
  return node
}

const httpBackend: Backend = {
  load: () => request<Raw>('GET', '/settings'),
  patch: (body) => request<Raw>('PATCH', '/settings', body),
}

export async function createBackend(): Promise<Backend> {
  if (import.meta.env.DEV && sessionStorage.getItem('neu_mock') === '1') return (await import('./mock.ts')).mockBackend()
  return httpBackend
}

/** Grundwert für `reset` im Mock. */
export const DEFAULTS = { ui: DEFAULT_UI, editor: DEFAULT_EDITOR }

/** `id` aus dem Namen wie im Server: ä wird ae, Rest wird `-`, bei Gleichheit `-2`. */
export function makeId(name: string, taken: string[]): string {
  const base =
    name
      .toLowerCase()
      .replace(/ä/g, 'ae')
      .replace(/ö/g, 'oe')
      .replace(/ü/g, 'ue')
      .replace(/ß/g, 'ss')
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 28) || 'feld'
  let id = base
  for (let n = 2; taken.includes(id); n++) id = `${base}-${n}`
  return id
}

export function newField(fields: FieldConfig[]): FieldConfig {
  const used = fields.map((f) => f.color.toLowerCase())
  const color = PALETTE.find((c) => !used.includes(c)) ?? PALETTE[fields.length % PALETTE.length]
  const name = ''
  return { id: '', name, color, color_dark: 'auto', text: 'auto', text_dark: 'auto', weight_day: 1, weight_evening: 1 }
}

export type SaveState = 'idle' | 'saving' | 'saved' | 'error'

export interface SettingsApi {
  data: Loaded | null
  /** Entwurf: gespeicherter Stand plus noch nicht gesendete Änderungen. */
  ui: UiConfig
  editor: Editor
  save: SaveState
  error: unknown
  conflict: boolean
  set(key: string, value: unknown): void
  reset(key: string): void
  /** Ersetzt `ui.fields`, sofort. */
  setFields(fields: FieldConfig[]): void
  /** `null` = gespeichert, sonst die Probleme, die der Server nennt. */
  saveToml(toml: string): Promise<string | null>
  resetAll(): Promise<void>
  reload(): Promise<void>
}

const DELAY = 350

export function useSettings(): SettingsApi {
  const [data, setData] = useState<Loaded | null>(null)
  const [draft, setDraft] = useState<{ ui: UiConfig; editor: Editor } | null>(null)
  const [save, setSave] = useState<SaveState>('idle')
  const [error, setError] = useState<unknown>(null)
  const [conflict, setConflict] = useState(false)
  const backend = useRef<Backend | null>(null)
  const version = useRef(0)
  const pending = useRef<{ set: Record<string, unknown>; reset: string[] }>({ set: {}, reset: [] })
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const busy = useRef<Promise<void>>(Promise.resolve())
  const problem = useRef<string | null>(null)

  const apply = useCallback((loaded: Loaded) => {
    version.current = loaded.version
    setData(loaded)
    let ui = loaded.ui
    let editor = loaded.editor
    // Noch nicht gesendete Änderungen bleiben sichtbar.
    for (const [key, value] of Object.entries(pending.current.set)) {
      if (key.startsWith('editor.')) editor = setValue(editor, key.slice(7), value)
      else ui = setValue(ui, key.slice(3), value)
    }
    setDraft({ ui, editor })
  }, [])

  const reload = useCallback(async () => {
    try {
      backend.current ??= await createBackend()
      apply(fromRaw(await backend.current.load()))
    } catch (e) {
      setError(e)
    }
  }, [apply])

  useEffect(() => {
    void reload()
    return () => clearTimeout(timer.current)
  }, [reload])

  const send = useCallback(
    (body: Patch): Promise<boolean> => {
      const run = async (): Promise<boolean> => {
        setSave('saving')
        try {
          const be = backend.current
          if (!be) return false
          const raw = await be.patch({ version: version.current, ...body })
          apply(fromRaw(raw))
          setSave('saved')
          setError(null)
          setConflict(false)
          return true
        } catch (e) {
          setSave('error')
          setError(e)
          problem.current = problemText(e)
          if (e instanceof ApiError && (e.status === 409 || e.status === 422)) {
            // Der Entwurf stimmt nicht mehr: zurück auf den gespeicherten Stand.
            setConflict(e.status === 409 && e.body.error === 'conflict')
            pending.current = { set: {}, reset: [] }
            await reload()
          }
          return false
        }
      }
      const next = busy.current.then(run)
      busy.current = next.then(() => undefined)
      return next
    },
    [apply, reload],
  )

  const flush = useCallback(() => {
    const body = pending.current
    if (!Object.keys(body.set).length && !body.reset.length) return
    pending.current = { set: {}, reset: [] }
    void send({ set: body.set, reset: body.reset })
  }, [send])

  const queue = useCallback(
    (key: string, value: unknown, isReset: boolean) => {
      setDraft((d) => {
        if (!d) return d
        const own = key.startsWith('editor.')
        const base = isReset ? valueOf(DEFAULTS, key) : value
        return own
          ? { ...d, editor: setValue(d.editor, key.slice(7), base) }
          : { ...d, ui: setValue(d.ui, key.slice(3), base) }
      })
      if (isReset) {
        delete pending.current.set[key]
        pending.current.reset.push(key)
      } else {
        pending.current.reset = pending.current.reset.filter((k) => k !== key)
        pending.current.set[key] = value
      }
      setSave('idle')
      clearTimeout(timer.current)
      timer.current = setTimeout(flush, DELAY)
    },
    [flush],
  )

  const setFields = useCallback(
    (fields: FieldConfig[]) => {
      clearTimeout(timer.current)
      pending.current.set = Object.fromEntries(
        Object.entries(pending.current.set).filter(([k]) => !k.startsWith('ui.fields.')),
      )
      setDraft((d) => (d ? { ...d, ui: { ...d.ui, fields } } : d))
      const rest = pending.current
      pending.current = { set: {}, reset: [] }
      void send({ set: { ...rest.set, 'ui.fields': fields }, reset: rest.reset })
    },
    [send],
  )

  const saveToml = useCallback(
    async (toml: string) => {
      clearTimeout(timer.current)
      pending.current = { set: {}, reset: [] }
      problem.current = null
      return (await send({ toml })) ? null : (problem.current ?? '')
    },
    [send],
  )

  const resetAll = useCallback(async () => {
    clearTimeout(timer.current)
    pending.current = { set: {}, reset: [] }
    await send({ reset: ['*'] })
  }, [send])

  return {
    data,
    ui: draft?.ui ?? data?.ui ?? DEFAULT_UI,
    editor: draft?.editor ?? data?.editor ?? DEFAULT_EDITOR,
    save,
    error,
    conflict,
    set: (key, value) => queue(key, value, false),
    reset: (key) => queue(key, undefined, true),
    setFields,
    saveToml,
    resetAll,
    reload,
  }
}

/** Probleme einer 422-Antwort, falls vorhanden. */
export function problemText(error: unknown): string | null {
  if (error instanceof ApiError && error.status === 422) return ((error.body as Partial<ApiErrorBody>).message ?? '').replace(/^invalid input: settings: /, '') || null
  return null
}
