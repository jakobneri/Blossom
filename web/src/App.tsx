import { useEffect, useState } from 'react'
import { ApiError, api, setCsrf, type Session } from './api.ts'
import { useI18n } from './i18n.tsx'
import InviteView from './views/InviteView.tsx'
import SetupView from './views/SetupView.tsx'

type State =
  | { status: 'loading' }
  | { status: 'setup' }
  | { status: 'anon'; localLogin: boolean }
  | { status: 'invite'; loggedIn: boolean }
  | { status: 'done' }

/** Einstieg: Setup-Assistent oder Anmeldung. Wer angemeldet ist, landet in der Oberfläche unter /neu. */
export default function App() {
  const { t } = useI18n()
  const [state, setState] = useState<State>({ status: 'loading' })
  const [error, setError] = useState('')

  const invite = new URLSearchParams(location.search).get('einladung')

  const enter = (session: Session) => {
    setCsrf(session.csrf_token)
    // Mit Einladungslink geht es erst nach dem Beitritt in die Oberfläche.
    if (invite) return setState({ status: 'invite', loggedIn: true })
    const next = new URLSearchParams(location.search).get('next')
    window.location.replace(next?.startsWith('/neu') ? next : '/neu')
    setState({ status: 'done' })
  }

  useEffect(() => {
    api
      .session()
      .then(enter)
      .catch((e: unknown) => {
        if (e instanceof ApiError && e.status === 401 && invite) {
          setState({ status: 'invite', loggedIn: false })
        } else if (e instanceof ApiError && e.status === 401) {
          // Frische Instanz: Setup-Assistent statt Login (ADR 0020).
          api
            .setupStatus()
            .then((st) =>
              setState(st.setup_required ? { status: 'setup' } : { status: 'anon', localLogin: st.local_login }),
            )
            .catch(() => setState({ status: 'anon', localLogin: false }))
        } else setError(e instanceof Error ? e.message : String(e))
      })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  if (error) return <Splash text={t('app.serverUnreachable', { error })} />
  if (state.status === 'loading' || state.status === 'done') return <Splash text={t('common.loading')} />
  if (state.status === 'invite')
    return (
      <InviteView
        token={invite ?? ''}
        loggedIn={state.loggedIn}
        onJoined={(session) => {
          if (session) setCsrf(session.csrf_token)
          window.location.replace('/neu')
        }}
        onLogin={() => api.setupStatus().then((st) => setState({ status: 'anon', localLogin: st.local_login }), () => setState({ status: 'anon', localLogin: true }))}
      >
        {(body) => <Splash text={t('app.splashTagline')}>{body}</Splash>}
      </InviteView>
    )
  if (state.status === 'setup') return <SetupView onDone={(session) => session && enter(session)} />
  return <Login localLogin={state.localLogin} onLoggedIn={enter} />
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

  const submitPasskey = async () => {
    setBusy(true)
    setLoginError('')
    try {
      onLoggedIn(await api.passkeyLogin())
    } catch (err) {
      // Abbrechen im Dialog des Geräts ist kein Fehler, der angezeigt werden muss.
      if (!(err instanceof DOMException && err.name === 'NotAllowedError')) setLoginError(t('app.loginPasskeyFailed'))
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
      {typeof window !== 'undefined' && 'PublicKeyCredential' in window && (
        <button type="button" className="button" disabled={busy} onClick={() => void submitPasskey()}>
          {t('app.loginPasskey')}
        </button>
      )}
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
