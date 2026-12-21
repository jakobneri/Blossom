// Aktiver Workspace (ADR 0021): der persönliche oder ein Team. Steuert den X-Workspace-Header in api.ts.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { api, setWorkspace, type Workspace, type WorkspaceRole } from './api.ts'
import { navigate } from './router.ts'
import { t, type TranslationKey } from './i18n.tsx'

const STORAGE_KEY = 'blossom_workspace'

export interface WorkspaceState {
  workspaces: Workspace[]
  /** Aktiver Team-Workspace; null heißt persönlich. */
  active: Workspace | null
  personal: Workspace | null
  teams: Workspace[]
  /** Gäste lesen nur. */
  readOnly: boolean
  isInstanceAdmin: boolean
  userId: string
  switchTo: (id: string | null) => void
  reload: () => Promise<void>
}

const Ctx = createContext<WorkspaceState | null>(null)

const FALLBACK: WorkspaceState = {
  workspaces: [],
  active: null,
  personal: null,
  teams: [],
  readOnly: false,
  isInstanceAdmin: false,
  userId: '',
  switchTo: () => {},
  reload: async () => {},
}

function storedId(): string | null {
  try {
    return localStorage.getItem(STORAGE_KEY)
  } catch {
    return null
  }
}

function storeId(id: string | null) {
  try {
    if (id) localStorage.setItem(STORAGE_KEY, id)
    else localStorage.removeItem(STORAGE_KEY)
  } catch {
    // localStorage nicht verfügbar: der Workspace gilt dann nur für diese Sitzung.
  }
}

export function WorkspaceProvider({
  children,
  userId,
  instanceRole,
}: {
  children: ReactNode
  userId: string
  instanceRole: string
}) {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [active, setActive] = useState<Workspace | null>(null)
  const [ready, setReady] = useState(false)
  const activeIdRef = useRef<string | null>(null)
  const readyRef = useRef(false)

  // Setzt den Header synchron, bevor Kinder Daten laden.
  const choose = useCallback((ws: Workspace | null) => {
    setWorkspace(ws?.id ?? null, ws?.role === 'guest')
    storeId(ws?.id ?? null)
    activeIdRef.current = ws?.id ?? null
    setActive(ws)
  }, [])

  const reload = useCallback(async () => {
    try {
      const list = await api.workspaces()
      setWorkspaces(list)
      const wanted = activeIdRef.current
      // Ein entfernter oder unbekannter Workspace fällt auf den persönlichen zurück.
      choose(wanted ? (list.find((w) => w.id === wanted && w.kind === 'team') ?? null) : null)
    } catch {
      // Netzfehler: der bisherige Workspace bleibt aktiv. Beim ersten Laden gilt der persönliche.
      if (!readyRef.current) activeIdRef.current = null
    }
  }, [choose])

  useEffect(() => {
    activeIdRef.current = storedId()
    void reload().finally(() => {
      readyRef.current = true
      setReady(true)
    })
  }, [reload])

  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState === 'visible') void reload()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [reload])

  const switchTo = useCallback(
    (id: string | null) => {
      const target = id ? workspaces.find((w) => w.id === id) : workspaces.find((w) => w.kind === 'personal')
      if (!target) return
      choose(target.kind === 'team' ? target : null)
      navigate({ page: 'folder', path: '' })
    },
    [workspaces, choose],
  )

  const value = useMemo<WorkspaceState>(
    () => ({
      workspaces,
      active,
      personal: workspaces.find((w) => w.kind === 'personal') ?? null,
      teams: workspaces.filter((w) => w.kind === 'team'),
      readOnly: active?.role === 'guest',
      isInstanceAdmin: instanceRole === 'admin',
      userId,
      switchTo,
      reload,
    }),
    [workspaces, active, instanceRole, userId, switchTo, reload],
  )

  if (!ready) return null
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}

export function useWorkspace(): WorkspaceState {
  return useContext(Ctx) ?? FALLBACK
}

export function roleLabel(role: WorkspaceRole): string {
  return t(`ws.role.${role}` as TranslationKey)
}

/** Farbton je Workspace aus dem Slug, damit jedes Team eine eigene Farbe hat. */
export function workspaceHue(ws: Pick<Workspace, 'slug'> | null): number {
  if (!ws) return 340
  let h = 0
  for (const c of ws.slug) h = (h * 31 + c.charCodeAt(0)) % 360
  return h
}
