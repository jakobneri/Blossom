// Nutzer-Einstellungen (ADR 0012): Laden, Vorschau, entprelltes Speichern und Live-Reload bei Fokus.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import {
  ApiError,
  api,
  type SettingsResponse,
  type SettingsSchema,
  type SettingsValues,
} from './api.ts'
import { DEFAULT_VALUES } from './settingsDefaults.ts'
import {
  TERMINAL_MONO_STACK,
  getPalette,
  loadStoredThemePreset,
  storeThemePreset,
  type ThemePalette,
  type ThemePresetId,
} from './theme.ts'

// oxlint-disable-next-line react/only-export-components
export { DEFAULT_VALUES }

const SAVE_DEBOUNCE_MS = 500

interface SettingsContextValue {
  values: SettingsValues
  schema: SettingsSchema | null
  version: number
  toml: string
  changed: string[]
  warnings: string[]
  pendingKeys: string[]
  errors: Record<string, string>
  saving: boolean
  loaded: boolean
  themePreset: ThemePresetId
  palette: ThemePalette
  setThemePreset: (id: ThemePresetId) => void
  preview: (key: string, value: unknown) => void
  save: () => Promise<void>
  reset: (keys: string[]) => Promise<void>
  replaceToml: (text: string) => Promise<void>
}

const DEFAULT_CTX: SettingsContextValue = {
  values: DEFAULT_VALUES,
  schema: null,
  version: 0,
  toml: '',
  changed: [],
  warnings: [],
  pendingKeys: [],
  errors: {},
  saving: false,
  loaded: false,
  themePreset: 'blossom_rose',
  palette: getPalette('blossom_rose'),
  setThemePreset: () => {},
  preview: () => {},
  save: async () => {},
  reset: async () => {},
  replaceToml: async () => {},
}

const SettingsContext = createContext<SettingsContextValue>(DEFAULT_CTX)

function cloneValues(v: SettingsValues): SettingsValues {
  return structuredClone(v)
}

function setNested(root: Record<string, unknown>, key: string, value: unknown) {
  const parts = key.split('.')
  let cur: Record<string, unknown> = root
  for (let i = 0; i < parts.length - 1; i++) {
    const p = parts[i]
    const next = cur[p]
    if (!next || typeof next !== 'object' || Array.isArray(next)) return
    cur = next as Record<string, unknown>
  }
  cur[parts[parts.length - 1]] = value
}

function applyOverlay(base: SettingsValues, pending: Record<string, unknown>): SettingsValues {
  const keys = Object.keys(pending)
  if (keys.length === 0) return base
  const copy = cloneValues(base)
  for (const k of keys) {
    setNested(copy as unknown as Record<string, unknown>, k, pending[k])
  }
  return copy
}

function parseFieldErrors(message: string, sentKeys: string[]): Record<string, string> {
  const out: Record<string, string> = { _global: message }
  for (const part of message.split(';')) {
    const trimmed = part.trim()
    const colon = trimmed.indexOf(':')
    if (colon > 0) {
      const k = trimmed.slice(0, colon).trim()
      if (sentKeys.includes(k) || k.includes('.')) {
        out[k] = trimmed.slice(colon + 1).trim()
      }
    }
  }
  return out
}

function matchesResetTarget(key: string, target: string): boolean {
  return target === '*' || key === target || key.startsWith(`${target}.`)
}

export function SettingsProvider({
  enabled = true,
  children,
}: {
  enabled?: boolean
  children: React.ReactNode
}) {
  const [server, setServer] = useState<SettingsResponse>({
    toml: '',
    version: 0,
    updated_at: null,
    values: DEFAULT_VALUES,
    changed: [],
    warnings: [],
  })
  const [loaded, setLoaded] = useState(false)
  const [schema, setSchema] = useState<SettingsSchema | null>(null)
  const [pending, setPending] = useState<Record<string, unknown>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [saving, setSaving] = useState(false)
  const [themePreset, setThemePresetState] = useState<ThemePresetId>(loadStoredThemePreset)

  const setThemePreset = useCallback((id: ThemePresetId) => {
    storeThemePreset(id)
    setThemePresetState(id)
  }, [])
  const palette = useMemo(() => getPalette(themePreset), [themePreset])

  const pendingRef = useRef<Record<string, unknown>>({})
  const versionRef = useRef(0)
  const timerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const chainRef = useRef<Promise<void>>(Promise.resolve())

  const applyServer = useCallback((res: SettingsResponse) => {
    versionRef.current = res.version
    setServer(res)
    setLoaded(true)
  }, [])

  // Beim Start (und bei Wechsel von `enabled` auf true) Einstellungen und Schema laden.
  useEffect(() => {
    if (!enabled) return
    let cancelled = false
    Promise.all([api.settings(), api.settingsSchema()])
      .then(([s, sc]) => {
        if (cancelled) return
        applyServer(s)
        setSchema(sc)
      })
      .catch(() => {
        // Fallback DEFAULT_VALUES bleibt aktiv, App startet auch ohne Server-Antwort.
      })
    return () => {
      cancelled = true
    }
  }, [enabled, applyServer])

  // Live-Reload ohne Polling: bei focus und visibilitychange auf sichtbar neu prüfen.
  useEffect(() => {
    if (!enabled) return
    const refreshIfChanged = () => {
      api
        .settings()
        .then((fresh) => {
          if (fresh.version !== versionRef.current) {
            applyServer(fresh)
          }
        })
        .catch(() => undefined)
    }
    const onVisibility = () => {
      if (document.visibilityState === 'visible') refreshIfChanged()
    }
    addEventListener('focus', refreshIfChanged)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      removeEventListener('focus', refreshIfChanged)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [enabled, applyServer])

  const values = useMemo(() => applyOverlay(server.values, pending), [server.values, pending])

  // Theme-Preset + optionale ui.colors.* und ui.font.* Überschreibungen anwenden.
  useEffect(() => {
    const docEl = document.documentElement
    const root = docEl.style
    const p = palette
    const c = values.ui.colors
    const overridden = new Set([...server.changed, ...Object.keys(pending)])
    const pickColor = (key: string, fallback: string, custom: string) => (overridden.has(key) ? custom : fallback)

    const bg = pickColor('ui.colors.background', p.bg, c.background)
    const surface = pickColor('ui.colors.surface', p.surface, c.surface)
    const raised = pickColor('ui.colors.surface_2', p.raised, c.surface_2)
    const border = pickColor('ui.colors.line', p.border, c.line)
    const ink = pickColor('ui.colors.text', p.ink, c.text)
    const inkMuted = pickColor('ui.colors.muted', p.inkMuted, c.muted)
    const focus = pickColor('ui.colors.accent', p.focus, c.accent)
    const accentSoft = pickColor('ui.colors.accent_soft', p.meta, c.accent_soft)
    const danger = pickColor('ui.colors.danger', p.danger, c.danger)
    const warn = pickColor('ui.colors.warn', p.warn, c.warn)
    const ok = pickColor('ui.colors.ok', p.ok, c.ok)

    docEl.dataset.theme = p.id
    docEl.dataset.mode = p.isLight ? 'light' : 'dark'
    root.colorScheme = p.isLight ? 'light' : 'dark'

    // Mods und Bots terminal tokens
    root.setProperty('--bg', bg)
    root.setProperty('--panel', p.panel)
    root.setProperty('--surface', surface)
    root.setProperty('--raised', raised)
    root.setProperty('--hover', p.hover)
    root.setProperty('--border', border)
    root.setProperty('--border-hi', p.borderHi)
    root.setProperty('--dot', p.dot)
    root.setProperty('--ink', ink)
    root.setProperty('--ink-dim', p.inkDim)
    root.setProperty('--ink-muted', inkMuted)
    root.setProperty('--focus', focus)
    root.setProperty('--focus-bg', overridden.has('ui.colors.accent') ? `color-mix(in srgb, ${focus} 14%, transparent)` : p.focusBg)
    root.setProperty('--on-focus', p.onFocus)
    root.setProperty('--on-solid', p.onSolid)
    root.setProperty('--cta-bg', p.ctaBg)
    root.setProperty('--cta-fg', p.ctaFg)
    root.setProperty('--accent-knowledge', p.knowledge)
    root.setProperty('--accent-knowledge-bg', p.knowledgeBg)
    root.setProperty('--accent-note', p.note)
    root.setProperty('--accent-note-bg', p.noteBg)
    root.setProperty('--accent-ok', ok)
    root.setProperty('--accent-ok-bg', p.okBg)
    root.setProperty('--accent-code', p.code)
    root.setProperty('--accent-code-bg', p.codeBg)
    root.setProperty('--accent-warn', warn)
    root.setProperty('--accent-warn-bg', p.warnBg)
    root.setProperty('--accent-meta', p.meta)
    root.setProperty('--accent-meta-bg', p.metaBg)
    root.setProperty('--accent-danger', danger)
    root.setProperty('--accent-danger-bg', p.dangerBg)

    // Legacy Blossom CSS variables mapped to active preset + overrides
    root.setProperty('--pink', focus)
    root.setProperty('--pink-soft', accentSoft)
    root.setProperty('--bg-2', surface)
    root.setProperty('--bg-3', raised)
    root.setProperty('--line', border)
    root.setProperty('--text', ink)
    root.setProperty('--muted', inkMuted)
    root.setProperty('--danger', danger)
    root.setProperty('--warn', warn)
    root.setProperty('--ok', ok)

    // Chart series synced with active preset's multi-hue semantic palette
    root.setProperty('--series-1', focus)
    root.setProperty('--series-2', p.note)
    root.setProperty('--series-3', ok)
    root.setProperty('--series-4', p.knowledge)
    root.setProperty('--series-5', p.code)
    root.setProperty('--series-6', p.meta)

    const monoFont = overridden.has('ui.font.mono') ? values.ui.font.mono : TERMINAL_MONO_STACK
    const uiFont = overridden.has('ui.font.family') ? values.ui.font.family : monoFont
    const fontSize = overridden.has('ui.font.size') ? values.ui.font.size : 13

    root.setProperty('--font-mono', monoFont)
    root.setProperty('--font-sans', uiFont)
    root.fontSize = `${fontSize}px`
    document.body.style.fontFamily = uiFont
    document.body.style.fontSize = `${fontSize}px`
  }, [values.ui, palette, server.changed, pending])

  useEffect(() => () => clearTimeout(timerRef.current), [])

  const save = useCallback(() => {
    clearTimeout(timerRef.current)
    chainRef.current = chainRef.current.then(async () => {
      const snapshot = { ...pendingRef.current }
      const keys = Object.keys(snapshot)
      if (keys.length === 0) return
      setSaving(true)
      const attempt = async (ver: number, toSend: Record<string, unknown>, retried: boolean): Promise<void> => {
        try {
          const updated = await api.patchSettings({ version: ver, set: toSend })
          applyServer(updated)
          setErrors({})
          const nextPending = { ...pendingRef.current }
          for (const k of Object.keys(toSend)) {
            if (Object.is(nextPending[k], toSend[k]) || JSON.stringify(nextPending[k]) === JSON.stringify(toSend[k])) {
              delete nextPending[k]
            }
          }
          pendingRef.current = nextPending
          setPending(nextPending)
        } catch (e) {
          if (e instanceof ApiError && e.status === 409 && !retried) {
            const fresh = await api.settings()
            applyServer(fresh)
            const merged = { ...pendingRef.current }
            if (Object.keys(merged).length > 0) {
              await attempt(fresh.version, merged, true)
            }
            return
          }
          if (e instanceof ApiError && e.status === 422) {
            const parsed = parseFieldErrors(e.message, Object.keys(toSend))
            setErrors(parsed)
            const nextPending = { ...pendingRef.current }
            let removedAny = false
            for (const k of Object.keys(toSend)) {
              if (k in parsed) {
                delete nextPending[k]
                removedAny = true
              }
            }
            if (!removedAny) {
              for (const k of Object.keys(toSend)) delete nextPending[k]
            }
            pendingRef.current = nextPending
            setPending(nextPending)
            return
          }
          setErrors({ _global: e instanceof Error ? e.message : String(e) })
        }
      }
      try {
        await attempt(versionRef.current, snapshot, false)
      } catch (e) {
        // z. B. Netzfehler beim Neuladen nach 409: melden, Kette aber nicht abreißen lassen.
        setErrors({ _global: e instanceof Error ? e.message : String(e) })
      } finally {
        setSaving(false)
      }
    })
    return chainRef.current
  }, [applyServer])

  const preview = useCallback(
    (key: string, value: unknown) => {
      const next = { ...pendingRef.current, [key]: value }
      pendingRef.current = next
      setPending(next)
      setErrors((prev) => {
        if (!prev[key] && !prev._global) return prev
        const copy = { ...prev }
        delete copy[key]
        delete copy._global
        return copy
      })
      clearTimeout(timerRef.current)
      timerRef.current = setTimeout(() => {
        void save()
      }, SAVE_DEBOUNCE_MS)
    },
    [save],
  )

  const reset = useCallback(
    (keys: string[]) => {
      clearTimeout(timerRef.current)
      const nextPending = { ...pendingRef.current }
      for (const k of Object.keys(nextPending)) {
        if (keys.some((target) => matchesResetTarget(k, target))) {
          delete nextPending[k]
        }
      }
      pendingRef.current = nextPending
      setPending(nextPending)

      chainRef.current = chainRef.current.then(async () => {
        setSaving(true)
        const attempt = async (ver: number, retried: boolean): Promise<void> => {
          try {
            const updated = await api.patchSettings({ version: ver, reset: keys })
            applyServer(updated)
            setErrors({})
          } catch (e) {
            if (e instanceof ApiError && e.status === 409 && !retried) {
              const fresh = await api.settings()
              applyServer(fresh)
              await attempt(fresh.version, true)
              return
            }
            setErrors({ _global: e instanceof Error ? e.message : String(e) })
          }
        }
        try {
          await attempt(versionRef.current, false)
        } catch (e) {
          setErrors({ _global: e instanceof Error ? e.message : String(e) })
        } finally {
          setSaving(false)
        }
      })
      return chainRef.current
    },
    [applyServer],
  )

  const replaceToml = useCallback(
    (text: string) => {
      clearTimeout(timerRef.current)
      pendingRef.current = {}
      setPending({})
      const run = chainRef.current.then(async () => {
        setSaving(true)
        try {
          const updated = await api.patchSettings({ version: versionRef.current, toml: text })
          applyServer(updated)
          setErrors({})
        } finally {
          setSaving(false)
        }
      })
      // Kette intakt halten, auch wenn replaceToml mit 422/409 abweist.
      chainRef.current = run.catch(() => undefined)
      return run
    },
    [applyServer],
  )

  const pendingKeys = useMemo(() => Object.keys(pending), [pending])

  const ctx = useMemo<SettingsContextValue>(
    () => ({
      values,
      schema,
      version: server.version,
      toml: server.toml,
      changed: server.changed,
      warnings: server.warnings,
      pendingKeys,
      errors,
      saving,
      loaded,
      themePreset,
      palette,
      setThemePreset,
      preview,
      save,
      reset,
      replaceToml,
    }),
    [values, schema, server, pendingKeys, errors, saving, loaded, themePreset, palette, setThemePreset, preview, save, reset, replaceToml],
  )

  return <SettingsContext.Provider value={ctx}>{children}</SettingsContext.Provider>
}

// oxlint-disable-next-line react/only-export-components
export function useSettings() {
  return useContext(SettingsContext)
}

/** Konfigurierte Knotengrenze: Handy-Wert bei Touch oder schmalem Viewport. */
export function graphMaxNodes(interaction: { max_nodes: number; max_nodes_mobile: number }): number {
  const mobile =
    typeof window !== 'undefined' &&
    (window.innerWidth <= 820 ||
      (typeof window.matchMedia === 'function' && window.matchMedia('(pointer: coarse)').matches))
  return mobile ? interaction.max_nodes_mobile : interaction.max_nodes
}
