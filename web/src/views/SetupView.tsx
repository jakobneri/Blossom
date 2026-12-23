import { useEffect, useState } from 'react'
import { api, setCsrf, type Session } from '../api.ts'
import { useI18n } from '../i18n.tsx'

type Step = 'start' | 'google' | 'restarting' | 'tested'

const col = { display: 'flex', flexDirection: 'column', gap: '8px', width: '100%' } as const
const small = { margin: 0, fontSize: '0.8rem' } as const

/** Ersteinrichtung im Browser (ADR 0020): Login-Methoden wählen, ersten Admin anlegen, Google führen. */
export default function SetupView({ onDone }: { onDone: (session: Session | null) => void }) {
  const { t } = useI18n()
  const [step, setStep] = useState<Step>('start')
  const [token, setToken] = useState(() => new URLSearchParams(location.search).get('token') ?? '')
  const [useLocal, setUseLocal] = useState(true)
  const [useGoogle, setUseGoogle] = useState(false)
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [password2, setPassword2] = useState('')
  const [session, setSession] = useState<Session | null>(null)
  const [publicUrl, setPublicUrl] = useState(location.origin)
  const [clientId, setClientId] = useState('')
  const [clientSecret, setClientSecret] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const fail = (err: unknown) => setError(err instanceof Error ? err.message : String(err))

  const submitStart = async (e: React.FormEvent) => {
    e.preventDefault()
    if (busy) return
    setError('')
    if (!useLocal && !useGoogle) return
    if (!useLocal) {
      setStep('google') // Google als einzige Methode: Admin entsteht beim ersten Google-Login
      return
    }
    if (password !== password2) {
      setError(t('setup.mismatch'))
      return
    }
    setBusy(true)
    try {
      const s = await api.setup({
        token: token.trim(),
        methods: useGoogle ? ['local', 'google'] : ['local'],
        email: email.trim(),
        password,
      })
      setCsrf(s.csrf_token)
      setSession(s)
      if (useGoogle) setStep('google')
      else {
        history.replaceState(null, '', '/')
        onDone(s)
      }
    } catch (err) {
      fail(err)
    } finally {
      setBusy(false)
    }
  }

  const submitGoogle = async (e: React.FormEvent) => {
    e.preventDefault()
    if (busy) return
    setBusy(true)
    setError('')
    try {
      await api.setupGoogle({
        ...(session ? {} : { token: token.trim(), email: email.trim() }),
        public_url: publicUrl.trim(),
        client_id: clientId.trim(),
        client_secret: clientSecret.trim(),
      })
      setStep('restarting')
    } catch (err) {
      fail(err)
    } finally {
      setBusy(false)
    }
  }

  // Nach dem Neustart: warten, bis der Server wieder antwortet.
  useEffect(() => {
    if (step !== 'restarting') return
    let stop = false
    const poll = async () => {
      await new Promise((r) => setTimeout(r, 2000))
      for (let i = 0; i < 60 && !stop; i++) {
        try {
          const r = await fetch('/health', { cache: 'no-store' })
          if (r.ok) {
            if (!stop) setStep('tested')
            return
          }
        } catch {
          // Server noch weg
        }
        await new Promise((r) => setTimeout(r, 1500))
      }
      if (!stop) setError(t('app.serverUnreachable', { error: 'timeout' }))
    }
    void poll()
    return () => {
      stop = true
    }
  }, [step, t])

  const redirect = `${publicUrl.trim().replace(/\/+$/, '')}/oauth/google/callback`

  return (
    <main className="splash">
      <div className="splash-box">
        <picture>
          <source srcSet="/marke/zeichen-dunkel.svg" media="(prefers-color-scheme: dark)" />
          <img src="/marke/zeichen-hell.svg" alt="" width={64} height={64} />
        </picture>
        <h1>Blossom</h1>
        <p className="muted">{step === 'start' ? t('setup.title') : t('setup.googleTitle')}</p>

        {step === 'start' && (
          <form onSubmit={submitStart} style={col}>
            <p className="muted" style={small}>{t('setup.intro')}</p>
            <input
              value={token}
              onChange={(e) => setToken(e.target.value)}
              placeholder={t('setup.token')}
              aria-label={t('setup.token')}
              autoComplete="off"
              required
            />
            <p className="muted" style={{ ...small, fontSize: '0.75rem' }}>{t('setup.tokenHint')}</p>
            <fieldset style={{ border: 'none', padding: 0, margin: '4px 0' }}>
              <legend className="muted" style={small}>{t('setup.methods')}</legend>
              <label style={{ display: 'block' }}>
                <input type="checkbox" checked={useLocal} onChange={(e) => setUseLocal(e.target.checked)} /> {t('setup.methodLocal')}
              </label>
              <label style={{ display: 'block' }}>
                <input type="checkbox" checked={useGoogle} onChange={(e) => setUseGoogle(e.target.checked)} /> {t('setup.methodGoogle')}
              </label>
            </fieldset>
            {useLocal ? (
              <>
                <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder={t('setup.email')} aria-label={t('setup.email')} autoComplete="username" required />
                <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={t('setup.password')} aria-label={t('setup.password')} autoComplete="new-password" minLength={10} required />
                <input type="password" value={password2} onChange={(e) => setPassword2(e.target.value)} placeholder={t('setup.password2')} aria-label={t('setup.password2')} autoComplete="new-password" required />
              </>
            ) : (
              <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder={t('setup.googleEmail')} aria-label={t('setup.googleEmail')} autoComplete="username" required />
            )}
            <button type="submit" className="button primary" disabled={busy || (!useLocal && !useGoogle)}>
              {busy ? t('app.loginChecking') : useGoogle ? t('setup.next') : t('setup.submit')}
            </button>
          </form>
        )}

        {step === 'google' && (
          <form onSubmit={submitGoogle} style={col}>
            <p className="muted" style={small}>{t('setup.gStep1')}</p>
            <input value={publicUrl} onChange={(e) => setPublicUrl(e.target.value)} placeholder={t('setup.publicUrl')} aria-label={t('setup.publicUrl')} required />
            <p className="muted" style={small}>{t('setup.gStep2')}</p>
            <code style={{ wordBreak: 'break-all', fontSize: '0.8rem' }}>{redirect}</code>
            <p className="muted" style={small}>{t('setup.gStep3')}</p>
            <p className="muted" style={small}>{t('setup.gStep4')}</p>
            <input value={clientId} onChange={(e) => setClientId(e.target.value)} placeholder={t('setup.clientId')} aria-label={t('setup.clientId')} autoComplete="off" required />
            <input type="password" value={clientSecret} onChange={(e) => setClientSecret(e.target.value)} placeholder={t('setup.clientSecret')} aria-label={t('setup.clientSecret')} autoComplete="off" required />
            <button type="submit" className="button primary" disabled={busy}>
              {busy ? t('app.loginChecking') : t('setup.googleSave')}
            </button>
            {session && (
              <button type="button" className="button" onClick={() => onDone(session)}>
                {t('setup.continue')}
              </button>
            )}
          </form>
        )}

        {step === 'restarting' && <p className="muted">{t('setup.restarting')}</p>}

        {step === 'tested' && (
          <div style={col}>
            <p className="muted" style={small}>{t('setup.restarted')}</p>
            <a className="button primary" href="/oauth/google/login?next=%2F">
              {t('setup.googleTest')}
            </a>
            {session && (
              <button type="button" className="button" onClick={() => onDone(session)}>
                {t('setup.continue')}
              </button>
            )}
            <p className="muted" style={{ ...small, fontSize: '0.75rem' }}>{t('setup.recovery')}</p>
          </div>
        )}

        {error && <p className="error" style={small}>{error}</p>}
      </div>
    </main>
  )
}
