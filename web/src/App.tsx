import { Suspense, lazy, useCallback, useEffect, useState } from 'react'
import { ApiError, api, onUnauthorized, setCsrf, type Session } from './api.ts'
import { SettingsProvider } from './settings.tsx'
import { linkProps, useRoute, type Route } from './router.ts'
import { embedded } from './embed.ts'
import Sidebar from './components/Sidebar.tsx'
import FolderView from './views/FolderView.tsx'
import NoteView from './views/NoteView.tsx'
import EntityView from './views/EntityView.tsx'
import CodesView from './views/CodesView.tsx'
import KnowledgeView from './views/KnowledgeView.tsx'
import SettingsView from './views/SettingsView.tsx'
import StatsView from './views/StatsView.tsx'

// three.js ist groß: nur laden, wenn der Graph geöffnet wird.
const GraphView = lazy(() => import('./views/GraphView.tsx'))
const CodeGraphView = lazy(() => import('./views/CodeGraphView.tsx'))
const AppearanceSettings = lazy(() => import('./views/AppearanceSettings.tsx'))

type State = { status: 'loading' } | { status: 'anon' } | { status: 'ok'; session: Session }

export default function App() {
  if (embedded) return <Embedded />
  return <WebApp />
}

/** Android-App: nur Graph oder Statistik, ohne Kopfzeile und Seitenleiste (ADR 0007). */
function Embedded() {
  const route = useRoute()
  return (
    <SettingsProvider>
      <div className="embedded">
        {route.page === 'stats' ? (
          <StatsView />
        ) : route.page === 'settings' ? (
          // Android „Darstellung“: nur die Einstellungs-Datei, nicht Clients/Tokens (ADR 0012).
          <Suspense fallback={<p className="muted pad">Lädt …</p>}>
            <div className="page settings">
              <AppearanceSettings />
            </div>
          </Suspense>
        ) : route.page === 'codes' ? (
          <CodesView />
        ) : route.page === 'code' ? (
          <Suspense fallback={<p className="muted pad">Graph lädt …</p>}>
            <CodeGraphView key={route.id} id={route.id} symbol={route.symbol} />
          </Suspense>
        ) : (
          <Suspense fallback={<p className="muted pad">Graph lädt …</p>}>
            <GraphView />
          </Suspense>
        )}
      </div>
    </SettingsProvider>
  )
}

function WebApp() {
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
        if (e instanceof ApiError && e.status === 401) setState({ status: 'anon' })
        else setError(e instanceof Error ? e.message : String(e))
      })
    const expired = () => setState({ status: 'anon' })
    onUnauthorized.addEventListener('401', expired)
    return () => onUnauthorized.removeEventListener('401', expired)
  }, [])

  if (error) return <Splash text={`Server nicht erreichbar: ${error}`} />
  if (state.status === 'loading') return <Splash text="Lädt …" />
  if (state.status === 'anon') return <Login />
  return (
    <SettingsProvider>
      <Shell session={state.session} />
    </SettingsProvider>
  )
}

function Splash({ text, children }: { text: string; children?: React.ReactNode }) {
  return (
    <main className="splash">
      <img src="/blossom-logo.svg" alt="" width={140} height={140} />
      <h1>Blossom</h1>
      <p>{text}</p>
      {children}
    </main>
  )
}

function Login() {
  const next = encodeURIComponent(location.pathname + location.search)
  return (
    <Splash text="Dein persönliches Gedächtnis.">
      <a className="button primary" href={`/oauth/google/login?next=${next}`}>
        Mit Google anmelden
      </a>
    </Splash>
  )
}

const NAV: { route: Route; label: string; page: Route['page'] }[] = [
  { route: { page: 'folder', path: '' }, label: 'Notizen', page: 'folder' },
  { route: { page: 'graph' }, label: 'Graph', page: 'graph' },
  { route: { page: 'codes' }, label: 'Code', page: 'codes' },
  { route: { page: 'knowledge' }, label: 'Agent-Wissen', page: 'knowledge' },
  { route: { page: 'stats' }, label: 'Statistik', page: 'stats' },
  { route: { page: 'settings' }, label: 'Einstellungen', page: 'settings' },
]

function Shell({ session }: { session: Session }) {
  const route = useRoute()
  // Ordnerbaum nach Änderungen (neue Notiz, verschoben, gelöscht) neu laden.
  const [treeVersion, setTreeVersion] = useState(0)
  const refreshTree = useCallback(() => setTreeVersion((v) => v + 1), [])
  // Menü (schmale Ansicht) gilt nur für die Route, auf der es geöffnet wurde.
  const [menuRoute, setMenuRoute] = useState<Route | null>(null)
  const menuOpen = menuRoute === route
  const setMenuOpen = (f: (open: boolean) => boolean) => setMenuRoute(f(menuOpen) ? route : null)

  const active =
    route.page === 'note' || route.page === 'entity'
      ? 'folder'
      : route.page === 'code' || route.page === 'codes'
        ? 'codes'
        : route.page
  return (
    <div className={`shell${menuOpen ? ' menu-open' : ''}`}>
      <header className="topbar">
        <button className="icon menu-toggle" onClick={() => setMenuOpen((o) => !o)} aria-label="Menü">
          ☰
        </button>
        <a className="brand" {...linkProps({ page: 'folder', path: '' })}>
          <img src="/blossom-logo.svg" alt="" width={28} height={28} />
          Blossom
        </a>
        <nav>
          {NAV.map((n) => (
            <a key={n.label} className={active === n.page ? 'active' : ''} {...linkProps(n.route)}>
              {n.label}
            </a>
          ))}
        </nav>
        <span className="user" title={session.email}>
          {session.name ?? session.email}
        </span>
      </header>
      <Sidebar route={route} version={treeVersion} onChanged={refreshTree} />
      <main className="content">
        <Page route={route} onChanged={refreshTree} />
      </main>
    </div>
  )
}

function Page({ route, onChanged }: { route: Route; onChanged: () => void }) {
  switch (route.page) {
    case 'folder':
      return <FolderView key={route.path} path={route.path} onChanged={onChanged} />
    case 'note':
      return <NoteView key={route.id} id={route.id} onChanged={onChanged} />
    case 'entity':
      return <EntityView key={route.id} id={route.id} />
    case 'graph':
      return (
        <Suspense fallback={<p className="muted pad">Graph lädt …</p>}>
          <GraphView />
        </Suspense>
      )
    case 'codes':
      return <CodesView />
    case 'code':
      return (
        <Suspense fallback={<p className="muted pad">Graph lädt …</p>}>
          <CodeGraphView key={route.id} id={route.id} symbol={route.symbol} />
        </Suspense>
      )
    case 'knowledge':
      return <KnowledgeView focus={route.focus} />
    case 'stats':
      return <StatsView />
    case 'settings':
      return <SettingsView />
  }
}
