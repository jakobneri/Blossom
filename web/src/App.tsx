import { Suspense, lazy, useCallback, useEffect, useRef, useState } from 'react'
import {
  ApiError,
  api,
  onUnauthorized,
  setCsrf,
  type Health,
  type MaintenanceReport,
  type Note,
  type Session,
} from './api.ts'
import { computeMaintenanceBadgeCount } from './maintenanceStorage.ts'
import { SettingsProvider, useSettings } from './settings.tsx'
import { linkProps, navigate, openInNewWindow, useRoute, type Route } from './router.ts'
import { embedded } from './embed.ts'
import { restoreDeletedNote } from './trash.ts'
import { nextThemePreset } from './theme.ts'
import { useI18n, type TranslationKey } from './i18n.tsx'
import CommandPalette from './components/CommandPalette.tsx'
import { AlertIcon, ExternalLinkIcon, MenuIcon, PaletteIcon, SearchIcon, UserIcon } from './components/Icons.tsx'
import Sidebar from './components/Sidebar.tsx'
import Toast, { type ToastItem } from './components/Toast.tsx'
import ContextMenu, { ConfirmDeleteDialog } from './fs/ContextMenu.tsx'
import MovePicker from './fs/MovePicker.tsx'
import QuickSwitcher from './fs/QuickSwitcher.tsx'
import SelectionBar from './fs/SelectionBar.tsx'
import { registerFsShortcuts } from './fs/shortcuts.ts'
import { useFsUi, type FsUi } from './fs/useFsUi.ts'
import FolderView from './views/FolderView.tsx'
import NoteView from './views/NoteView.tsx'
import EntityView from './views/EntityView.tsx'
import CodesView from './views/CodesView.tsx'
import KnowledgeView from './views/KnowledgeView.tsx'
import MaintenanceView from './views/MaintenanceView.tsx'
import SettingsView from './views/SettingsView.tsx'
import TeamsView from './views/TeamsView.tsx'
import WorkspaceSwitcher from './components/WorkspaceSwitcher.tsx'
import { WorkspaceProvider, useWorkspace } from './workspace.tsx'
import StatsView from './views/StatsView.tsx'
import TrashView from './views/TrashView.tsx'
import SetupView from './views/SetupView.tsx'

// three.js ist groß: nur laden, wenn der Graph geöffnet wird.
const GraphView = lazy(() => import('./views/GraphView.tsx'))
const CodeGraphView = lazy(() => import('./views/CodeGraphView.tsx'))

type State = { status: 'loading' } | { status: 'setup' } | { status: 'anon'; localLogin: boolean } | { status: 'ok'; session: Session }

export default function App() {
  if (embedded) return <Embedded />
  return <WebApp />
}

/** Android-App: nur Graph oder Statistik, ohne Kopfzeile und Seitenleiste (ADR 0007). */
function Embedded() {
  const route = useRoute()
  const { t } = useI18n()
  return (
    <SettingsProvider>
      <div className="embedded">
        {route.page === 'stats' ? (
          <StatsView />
        ) : route.page === 'codes' ? (
          <CodesView />
        ) : route.page === 'code' ? (
          <Suspense fallback={<p className="muted pad">{t('app.graphLoading')}</p>}>
            <CodeGraphView key={route.id} id={route.id} symbol={route.symbol} />
          </Suspense>
        ) : (
          <Suspense fallback={<p className="muted pad">{t('app.graphLoading')}</p>}>
            <GraphView />
          </Suspense>
        )}
      </div>
    </SettingsProvider>
  )
}

function WebApp() {
  const { t } = useI18n()
  const [state, setState] = useState<State>({ status: 'loading' })
  const [error, setError] = useState('')

  useEffect(() => {
    api
      .session()
      .then((session) => {
        setCsrf(session.csrf_token)
        setState({ status: 'ok', session })
      })
      .catch((e: unknown) => {
        if (e instanceof ApiError && e.status === 401) {
          // Frische Instanz: Setup-Assistent statt Login (ADR 0020).
          api
            .setupStatus()
            .then((st) =>
              setState(st.setup_required ? { status: 'setup' } : { status: 'anon', localLogin: st.local_login }),
            )
            .catch(() => setState({ status: 'anon', localLogin: false }))
        } else setError(e instanceof Error ? e.message : String(e))
      })
    const expired = () => setState((s) => (s.status === 'ok' ? { status: 'anon', localLogin: true } : s))
    onUnauthorized.addEventListener('401', expired)
    return () => onUnauthorized.removeEventListener('401', expired)
  }, [])

  if (error) return <Splash text={t('app.serverUnreachable', { error })} />
  if (state.status === 'loading') return <Splash text={t('common.loading')} />
  if (state.status === 'setup')
    return (
      <SetupView
        onDone={(session) => {
          if (!session) return
          setCsrf(session.csrf_token)
          setState({ status: 'ok', session })
        }}
      />
    )
  if (state.status === 'anon')
    return (
      <Login
        localLogin={state.localLogin}
        onLoggedIn={(session) => {
          setCsrf(session.csrf_token)
          setState({ status: 'ok', session })
        }}
      />
    )
  return (
    <SettingsProvider>
      <WorkspaceProvider userId={state.session.user_id} instanceRole={state.session.role}>
        <Shell session={state.session} />
      </WorkspaceProvider>
    </SettingsProvider>
  )
}

function Splash({ text, children }: { text: string; children?: React.ReactNode }) {
  return (
    <main className="splash">
      <div className="splash-box">
        <picture>
          <source srcSet="/marke/zeichen-dunkel.svg" media="(prefers-color-scheme: dark)" />
          <img src="/marke/zeichen-hell.svg" alt="" width={64} height={64} />
        </picture>
        <h1>Blossom</h1>
        <p className="muted">{text}</p>
        {children}
      </div>
    </main>
  )
}

function Login({ onLoggedIn, localLogin }: { onLoggedIn: (session: Session) => void; localLogin: boolean }) {
  const { locale, setLocale, t } = useI18n()
  const next = encodeURIComponent(location.pathname + location.search)
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [loginError, setLoginError] = useState('')

  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')

  const submitPassword = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!email.trim() || !password || busy) return
    setBusy(true)
    setLoginError('')
    try {
      onLoggedIn(await api.loginWithPassword(email.trim(), password))
    } catch (err) {
      setLoginError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  const submitToken = async (e: React.FormEvent) => {
    e.preventDefault()
    const trimmed = token.trim()
    if (!trimmed || busy) return
    setBusy(true)
    setLoginError('')
    try {
      const session = await api.loginWithToken(trimmed)
      onLoggedIn(session)
    } catch (err) {
      setLoginError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Splash text={t('app.splashTagline')}>
      <a className="button primary" href={`/oauth/google/login?next=${next}`} data-tip={t('app.loginGoogleTip')}>
        {t('app.loginGoogle')}
      </a>
      {localLogin && (
        <form
          onSubmit={submitPassword}
          style={{ display: 'flex', flexDirection: 'column', gap: '8px', width: '100%', marginTop: '6px' }}
        >
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder={t('app.loginEmail')}
            aria-label={t('app.loginEmail')}
            autoComplete="username"
          />
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder={t('app.loginPassword')}
            aria-label={t('app.loginPassword')}
            autoComplete="current-password"
          />
          <button type="submit" className="button primary" disabled={busy || !email.trim() || !password}>
            {busy ? t('app.loginChecking') : t('app.loginPasswordBtn')}
          </button>
        </form>
      )}
      <form
        onSubmit={submitToken}
        style={{
          display: 'flex',
          flexDirection: 'column',
          gap: '8px',
          width: '100%',
          marginTop: '6px',
        }}
      >
        <input
          type="password"
          value={token}
          onChange={(e) => setToken(e.target.value)}
          placeholder={t('app.loginTokenPlaceholder')}
          aria-label={t('app.loginTokenLabel')}
          autoComplete="off"
        />
        <button type="submit" className="button" disabled={busy || !token.trim()}>
          {busy ? t('app.loginChecking') : t('app.loginTokenBtn')}
        </button>
        {loginError && (
          <p className="error" style={{ margin: 0, fontSize: '0.85rem' }}>
            {loginError}
          </p>
        )}
      </form>
      <div style={{ display: 'flex', gap: '6px', marginTop: '6px' }}>
        <button
          type="button"
          className={`button small${locale === 'de' ? ' primary' : ''}`}
          onClick={() => setLocale('de')}
        >
          DE
        </button>
        <button
          type="button"
          className={`button small${locale === 'en' ? ' primary' : ''}`}
          onClick={() => setLocale('en')}
        >
          EN
        </button>
      </div>
    </Splash>
  )
}

function routeBreadcrumb(route: Route, t: (key: TranslationKey, vars?: Record<string, string | number>) => string): string {
  switch (route.page) {
    case 'folder':
      return route.path ? t('crumb.notesPath', { path: route.path.toUpperCase() }) : t('crumb.notesRoot')
    case 'note':
      return t('crumb.noteEditor')
    case 'entity':
      return t('crumb.entity')
    case 'graph':
      return t('crumb.graph')
    case 'codes':
      return t('crumb.codes')
    case 'code':
      return route.symbol ? t('crumb.codeSymbol', { symbol: route.symbol.toUpperCase() }) : t('crumb.codeGraph')
    case 'knowledge':
      return t('crumb.knowledge')
    case 'maintenance':
      return t('crumb.maintenance')
    case 'stats':
      return t('crumb.stats')
    case 'settings':
      return t('crumb.settings')
    case 'teams':
      return t('crumb.teams')
    case 'trash':
      return t('crumb.trash')
  }
}

function routeContext(route: Route, t: (key: TranslationKey, vars?: Record<string, string | number>) => string): string {
  switch (route.page) {
    case 'folder':
      return t('ctx.folder', { path: route.path || t('ctx.allFolders') })
    case 'note':
      return t('ctx.note', { id: route.id })
    case 'entity':
      return t('ctx.entity', { id: route.id })
    case 'graph':
      return t('ctx.graph')
    case 'codes':
      return t('ctx.codes')
    case 'code':
      return `${t('ctx.code', { id: route.id })}${route.symbol ? ` · ${route.symbol}` : ''}`
    case 'knowledge':
      return t('ctx.knowledge')
    case 'maintenance':
      return t('ctx.maintenance')
    case 'stats':
      return t('ctx.stats')
    case 'settings':
      return t('ctx.settings')
    case 'teams':
      return t('ctx.teams')
    case 'trash':
      return t('ctx.trash')
  }
}

function Shell({ session }: { session: Session }) {
  const route = useRoute()
  const { palette, themePreset, setThemePreset, values, loaded } = useSettings()
  const { t } = useI18n()
  // Die neue Oberfläche ist der Standard (ADR 0026); die alte bleibt unter /f/ und allen alten Links.
  const neuEnabled = loaded && (values.ui as { neu_enabled?: boolean }).neu_enabled === true
  useEffect(() => {
    if (neuEnabled && window.location.pathname === '/') window.location.replace('/neu')
  }, [neuEnabled])
  const [cmdOpen, setCmdOpen] = useState(false)
  const [health, setHealth] = useState<Health | null>(null)
  // Ordnerbaum nach Änderungen (neue Notiz, verschoben, gelöscht) neu laden.
  const [treeVersion, setTreeVersion] = useState(0)
  const refreshTree = useCallback(() => setTreeVersion((v) => v + 1), [])
  // Workspace-Wechsel: Seitenleiste und Seite werden per key neu aufgebaut (kein Mischen alter Daten).
  const ws = useWorkspace()
  const wsKey = ws.active?.id ?? 'personal'
  const [maintenanceReport, setMaintenanceReport] = useState<MaintenanceReport | null>(null)
  const [dismissSeq, setDismissSeq] = useState(0)
  const refreshMaintenance = useCallback(() => {
    api
      .maintenance()
      .then(setMaintenanceReport)
      .catch(() => undefined)
  }, [])
  useEffect(() => {
    refreshMaintenance()
    api
      .health()
      .then(setHealth)
      .catch(() => undefined)
  }, [refreshMaintenance])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        if (e.target instanceof HTMLElement && e.target.closest('.cm-editor')) return
        e.preventDefault()
        setCmdOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
  const handleDismissChanged = useCallback(() => setDismissSeq((s) => s + 1), [])
  void dismissSeq
  const maintenanceBadge = computeMaintenanceBadgeCount(maintenanceReport)
  const toastSeq = useRef(0)
  const [toasts, setToasts] = useState<ToastItem[]>([])
  const dismissToast = useCallback((id: number) => {
    setToasts((cur) => cur.filter((t) => t.id !== id))
  }, [])
  const pushToast = useCallback((toast: Omit<ToastItem, 'id'>) => {
    const id = ++toastSeq.current
    setToasts((cur) => [...cur, { ...toast, id }])
  }, [])
  const fsUi = useFsUi({ route, treeVersion, pushToast, refreshTree })

  const handleNoteDeleted = useCallback(
    (deleted: Note) => {
      pushToast({
        text: t('app.noteDeleted'),
        actionLabel: t('app.undo'),
        durationMs: 8000,
        onAction: async () => {
          try {
            const restored = await restoreDeletedNote(deleted.id, deleted.version)
            refreshTree()
            pushToast({
              text: t('app.restoredPath', { path: restored.path }),
              tone: 'ok',
              durationMs: 4000,
            })
          } catch (e) {
            if (e instanceof ApiError && e.status === 409) {
              pushToast({
                text: t('app.restoreConflict'),
                tone: 'warn',
                durationMs: 6000,
              })
            } else {
              pushToast({
                text: t('app.restoreFailed', { error: (e as Error).message }),
                tone: 'error',
                durationMs: 6000,
              })
            }
          }
        },
      })
    },
    [pushToast, refreshTree, t],
  )
  const createNewNote = useCallback(async () => {
    const folder = route.page === 'folder' && route.path ? route.path : 'Inbox'
    const n = await api.createNote({ title: t('common.newNoteTitle'), path: `${folder}/` })
    refreshTree()
    navigate({ page: 'note', id: n.id })
  }, [route, refreshTree, t])

  // Menü (schmale Ansicht) gilt nur für die Route, auf der es geöffnet wurde.
  const [menuRoute, setMenuRoute] = useState<Route | null>(null)
  const menuOpen = menuRoute === route
  const setMenuOpen = useCallback(
    (f: (open: boolean) => boolean) => setMenuRoute((prev) => (f(prev === route) ? route : null)),
    [route],
  )
  const toggleSidebar = useCallback(() => {
    if (window.innerWidth <= 820) setMenuOpen((o) => !o)
    else fsUi.toggleSidebarCollapsed()
  }, [fsUi, setMenuOpen])

  const fsUiRef = useRef(fsUi)
  const routeRef = useRef(route)
  const toggleSidebarRef = useRef(toggleSidebar)

  useEffect(() => {
    fsUiRef.current = fsUi
  }, [fsUi])

  useEffect(() => {
    routeRef.current = route
  }, [route])

  useEffect(() => {
    toggleSidebarRef.current = toggleSidebar
  }, [toggleSidebar])

  useEffect(
    () =>
      registerFsShortcuts({
        getFsUi: () => fsUiRef.current,
        getRoute: () => routeRef.current,
        onToggleSidebar: () => toggleSidebarRef.current(),
      }),
    [],
  )

  const swipeStart = useRef<{ x: number; y: number } | null>(null)
  const onTouchStart = (e: React.TouchEvent) => {
    if (window.innerWidth > 820 || e.touches.length !== 1) return
    const touch = e.touches[0]
    if (!menuOpen && touch.clientX > 28) return
    swipeStart.current = { x: touch.clientX, y: touch.clientY }
  }
  const onTouchEnd = (e: React.TouchEvent) => {
    const start = swipeStart.current
    swipeStart.current = null
    if (!start || e.changedTouches.length !== 1) return
    const touch = e.changedTouches[0]
    const dx = touch.clientX - start.x
    const dy = touch.clientY - start.y
    if (Math.abs(dy) > 45) return
    if (!menuOpen && dx > 55) setMenuOpen(() => true)
    else if (menuOpen && dx < -55) setMenuOpen(() => false)
  }

  const latestToast = toasts[toasts.length - 1]
  const serverDegraded = health != null && health.status !== 'ok'
  const embedFailed = health?.embed_model === 'failed'

  return (
    <div
      className={`shell${menuOpen ? ' menu-open' : ''}${fsUi.sidebarCollapsed ? ' sidebar-collapsed' : ''}`}
      onTouchStart={onTouchStart}
      onTouchEnd={onTouchEnd}
    >
      <header className="topbar">
        <div className="topbar-left">
          <button
            className="icon-btn menu-toggle"
            onClick={toggleSidebar}
            aria-label={t('app.menu')}
            data-tip={t('app.menuTip')}
            data-tip-pos="bottom"
          >
            <MenuIcon size={16} />
          </button>
          <a
            className="brand"
            {...linkProps({ page: 'folder', path: '' })}
            data-tip={t('app.brandTip')}
            data-tip-pos="bottom"
          >
            <img src="/blossom-logo.svg" alt="" width={20} height={20} />
            BLOSSOM
          </a>
          <span className="topbar-sep" aria-hidden="true">
            |
          </span>
          <span className="topbar-crumb">{routeBreadcrumb(route, t)}</span>
        </div>

        <div className="topbar-right">
          {neuEnabled && (
            <a className="topbar-neu" href="/neu">
              {t('app.neuLink')}
            </a>
          )}
          {serverDegraded && (
            <span
              className="topbar-alert"
              aria-label={t('app.serverStatusWarn')}
              data-tip={t('app.serverStatusTip', { status: t('app.serverStatusWarn') })}
              data-tip-pos="bottom"
            >
              <AlertIcon size={15} />
            </span>
          )}
          <button
            type="button"
            className="icon-btn small"
            onClick={() => openInNewWindow(route)}
            aria-label={t('app.newWindowTip')}
            data-tip={t('app.newWindowTip')}
            data-tip-pos="bottom"
          >
            <ExternalLinkIcon size={14} />
          </button>
          <button
            type="button"
            className="icon-btn small quick-open-btn"
            onClick={() => fsUi.setQuickOpen(true)}
            aria-label="Schnellwechsler öffnen"
            title="Schnellwechsler (Strg+P)"
          >
            <SearchIcon size={14} />
          </button>
          <button
            type="button"
            className="button small topbar-cmd-btn"
            onClick={() => setCmdOpen(true)}
            aria-label={t('app.cmdTip')}
            data-tip={t('app.cmdTip')}
            data-tip-pos="bottom-end"
          >
            <SearchIcon size={13} />
            <kbd className="kbd-hint">Ctrl+K</kbd>
          </button>
          <WorkspaceSwitcher />
          <span className="user" data-tip={t('app.loggedInAs', { email: session.email })} data-tip-pos="bottom-end">
            <UserIcon size={13} />
            <span>{session.name ?? session.email}</span>
          </span>
        </div>
      </header>

      {menuOpen && (
        <div
          className="sidebar-backdrop"
          aria-hidden="true"
          onClick={() => setMenuOpen(() => false)}
        />
      )}
      <Sidebar
        key={`sidebar-${wsKey}`}
        route={route}
        version={treeVersion}
        maintenanceBadge={maintenanceBadge}
        fsUi={fsUi}
      />

      <main className={`content${ws.readOnly ? ' ws-readonly' : ''}`} key={`content-${wsKey}`}>
        {ws.readOnly && <p className="banner ws-guest-banner">{t('ws.guestBanner')}</p>}
        <Page
          route={route}
          treeVersion={treeVersion}
          fsUi={fsUi}
          onChanged={refreshTree}
          onDeleted={handleNoteDeleted}
          onMaintenanceReport={setMaintenanceReport}
          onMaintenanceDismissChanged={handleDismissChanged}
          onMaintenanceChanged={refreshMaintenance}
        />
      </main>

      <footer className="statusbar">
        <div className="statusbar-left">
          <span className="status-context">{routeContext(route, t)}</span>
        </div>
        <div className="statusbar-right">
          {latestToast ? (
            <span className={`status-toast ${latestToast.tone ?? 'info'}`}>» {latestToast.text}</span>
          ) : (
            <span className="muted">{t('app.readyHint')}</span>
          )}
          {embedFailed && (
            <>
              <span className="topbar-sep" aria-hidden="true">
                |
              </span>
              <span className="error status-embed-err" data-tip={t('app.embedTip')} data-tip-pos="top">
                <AlertIcon size={12} />
                <span>{t('app.embedError')}</span>
              </span>
            </>
          )}
          <span className="topbar-sep" aria-hidden="true">
            |
          </span>
          <button
            type="button"
            className="icon-btn small ghost"
            onClick={() => {
              const next = nextThemePreset(themePreset)
              setThemePreset(next)
            }}
            aria-label={t('app.presetTip')}
            data-tip={`${palette.name} · ${t('app.presetTip')}`}
            data-tip-pos="top-end"
          >
            <PaletteIcon size={14} />
          </button>
        </div>
      </footer>

      <SelectionBar fsUi={fsUi} />
      <ContextMenu menu={fsUi.menu} onClose={fsUi.closeMenu} />
      <MovePicker
        open={fsUi.movePickerItems !== null}
        items={fsUi.movePickerItems ?? []}
        folders={fsUi.folders}
        onSelect={(target) => fsUi.moveItemsTo(fsUi.movePickerItems ?? [], target)}
        onCreateFolder={fsUi.createFolderInPicker}
        onClose={fsUi.closeMovePicker}
      />
      <ConfirmDeleteDialog state={fsUi.deleteConfirm} onClose={fsUi.closeDeleteConfirm} />
      <QuickSwitcher open={fsUi.quickOpen} onClose={() => fsUi.setQuickOpen(false)} />
      <Toast items={toasts} onDismiss={dismissToast} />
      <CommandPalette open={cmdOpen} onClose={() => setCmdOpen(false)} onNewNote={createNewNote} />
    </div>
  )
}

function Page({
  route,
  treeVersion,
  fsUi,
  onChanged,
  onDeleted,
  onMaintenanceReport,
  onMaintenanceDismissChanged,
  onMaintenanceChanged,
}: {
  route: Route
  treeVersion: number
  fsUi: FsUi
  onChanged: () => void
  onDeleted: (note: Note) => void
  onMaintenanceReport: (report: MaintenanceReport) => void
  onMaintenanceDismissChanged: () => void
  onMaintenanceChanged: () => void
}) {
  const { t } = useI18n()
  switch (route.page) {
    case 'folder':
      return <FolderView key={route.path} path={route.path} version={treeVersion} fsUi={fsUi} />
    case 'note':
      return (
        <NoteView
          key={route.id}
          id={route.id}
          treeVersion={treeVersion}
          fsUi={fsUi}
          onChanged={onChanged}
          onDeleted={onDeleted}
        />
      )
    case 'trash':
      return <TrashView onChanged={onChanged} />
    case 'entity':
      return <EntityView key={route.id} id={route.id} />
    case 'graph':
      return (
        <Suspense fallback={<p className="muted pad">{t('app.graphLoading')}</p>}>
          <GraphView />
        </Suspense>
      )
    case 'codes':
      return <CodesView />
    case 'code':
      return (
        <Suspense fallback={<p className="muted pad">{t('app.graphLoading')}</p>}>
          <CodeGraphView key={route.id} id={route.id} symbol={route.symbol} />
        </Suspense>
      )
    case 'knowledge':
      return <KnowledgeView focus={route.focus} onMaintenanceChanged={onMaintenanceChanged} />
    case 'maintenance':
      return (
        <MaintenanceView
          onReport={onMaintenanceReport}
          onDismissChanged={onMaintenanceDismissChanged}
        />
      )
    case 'stats':
      return <StatsView />
    case 'settings':
      return <SettingsView />
    case 'teams':
      return <TeamsView />
  }
}
