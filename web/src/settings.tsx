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

  // ui.colors.* und ui.font.* auf CSS-Variablen und Body anwenden.
  useEffect(() => {
    const root = document.documentElement.style
    const c = values.ui.colors
    root.setProperty('--pink', c.accent)
    root.setProperty('--pink-soft', c.accent_soft)
    root.setProperty('--bg', c.background)
    root.setProperty('--bg-2', c.surface)
    root.setProperty('--bg-3', c.surface_2)
    root.setProperty('--line', c.line)
    root.setProperty('--text', c.text)
    root.setProperty('--muted', c.muted)
    root.setProperty('--danger', c.danger)
    root.setProperty('--warn', c.warn)
    root.setProperty('--ok', c.ok)

    root.setProperty('--font-sans', values.ui.font.family)
    root.setProperty('--font-mono', values.ui.font.mono)
    root.fontSize = `${values.ui.font.size}px`
    document.body.style.fontFamily = values.ui.font.family
    document.body.style.fontSize = `${values.ui.font.size}px`
  }, [values.ui])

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
      preview,
      save,
      reset,
      replaceToml,
    }),
    [values, schema, server, pendingKeys, errors, saving, loaded, preview, save, reset, replaceToml],
  )

  return <SettingsContext.Provider value={ctx}>{children}</SettingsContext.Provider>
}

// oxlint-disable-next-line react/only-export-components
export function useSettings() {
  return useContext(SettingsContext)
}
