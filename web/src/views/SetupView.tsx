import { useState } from 'react'
import { api, setCsrf, type Session } from '../api.ts'
import { useI18n } from '../i18n.tsx'

/** Ersteinrichtung im Browser (ADR 0020): erster Admin und Login-Methoden. */
export default function SetupView({ onDone }: { onDone: (session: Session) => void }) {
  const { t } = useI18n()
  const [token, setToken] = useState(() => new URLSearchParams(location.search).get('token') ?? '')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [password2, setPassword2] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (busy) return
    if (password !== password2) {
      setError(t('setup.mismatch'))
      return
    }
    setBusy(true)
    setError('')
    try {
      const session = await api.setup({ token: token.trim(), methods: ['local'], email: email.trim(), password })
      setCsrf(session.csrf_token)
      history.replaceState(null, '', '/')
      onDone(session)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="splash">
      <div className="splash-box">
        <img src="/blossom-logo.svg" alt="" width={104} height={104} />
        <h1>BLOSSOM</h1>
        <p className="muted">{t('setup.title')}</p>
        <p className="muted" style={{ fontSize: '0.85rem' }}>{t('setup.intro')}</p>
        <form onSubmit={submit} style={{ display: 'flex', flexDirection: 'column', gap: '8px', width: '100%' }}>
          <input
            value={token}
            onChange={(e) => setToken(e.target.value)}
            placeholder={t('setup.token')}
            aria-label={t('setup.token')}
            autoComplete="off"
            required
          />
          <p className="muted" style={{ margin: 0, fontSize: '0.75rem' }}>{t('setup.tokenHint')}</p>
          <fieldset style={{ border: 'none', padding: 0, margin: '4px 0' }}>
            <legend className="muted" style={{ fontSize: '0.85rem' }}>{t('setup.methods')}</legend>
            <label style={{ display: 'block' }}>
              <input type="checkbox" checked readOnly /> {t('setup.methodLocal')}
            </label>
            <label style={{ display: 'block', opacity: 0.5 }}>
              <input type="checkbox" disabled /> {t('setup.methodGoogle')}
            </label>
          </fieldset>
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder={t('setup.email')}
            aria-label={t('setup.email')}
            autoComplete="username"
            required
          />
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder={t('setup.password')}
            aria-label={t('setup.password')}
            autoComplete="new-password"
            minLength={10}
            required
          />
          <input
            type="password"
            value={password2}
            onChange={(e) => setPassword2(e.target.value)}
            placeholder={t('setup.password2')}
            aria-label={t('setup.password2')}
            autoComplete="new-password"
            required
          />
          <button type="submit" className="button primary" disabled={busy}>
            {busy ? t('app.loginChecking') : t('setup.submit')}
          </button>
          {error && <p className="error" style={{ margin: 0, fontSize: '0.85rem' }}>{error}</p>}
        </form>
      </div>
    </main>
  )
}
