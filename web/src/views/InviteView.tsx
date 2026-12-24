import { useEffect, useState } from 'react'
import { ApiError, api, setCsrf, type InvitePreview, type Session } from '../api.ts'
import { useI18n } from '../i18n.tsx'

/** Seite zum Einladungslink: mit Konto beitreten oder ein Konto anlegen. Der Link bleibt in der Adresse. */
export default function InviteView({
  token,
  loggedIn,
  onJoined,
  onLogin,
  children,
}: {
  token: string
  loggedIn: boolean
  /** Nach dem Beitritt; mit neuer Sitzung, wenn ein Konto angelegt wurde. */
  onJoined: (session?: Session) => void
  onLogin: () => void
  children: (body: React.ReactNode) => React.ReactNode
}) {
  const { t } = useI18n()
  const [preview, setPreview] = useState<InvitePreview | null | 'invalid'>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [name, setName] = useState('')

  useEffect(() => {
    api.invitePreview(token).then(
      (p) => {
        setPreview(p)
        if (p.email) setEmail(p.email)
      },
      () => setPreview('invalid'),
    )
  }, [token])

  const fail = (e: unknown) => setError(t('invite.failed', { reason: e instanceof Error ? e.message : String(e) }))
  const join = async () => {
    setBusy(true)
    setError('')
    try {
      await api.inviteAccept(token)
      onJoined()
    } catch (e) {
      fail(e)
      setBusy(false)
    }
  }
  const signup = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      const session = await api.inviteSignup(token, { email: email.trim(), password, ...(name.trim() ? { name: name.trim() } : {}) })
      setCsrf(session.csrf_token)
      onJoined(session)
    } catch (err) {
      fail(err instanceof ApiError && err.status === 404 ? new Error(t('invite.invalid')) : err)
      setBusy(false)
    }
  }

  if (preview === null) return <>{children(<p className="muted">{t('common.loading')}</p>)}</>
  if (preview === 'invalid') return <>{children(<p className="error">{t('invite.invalid')}</p>)}</>
  return (
    <>
      {children(
        <>
          <h2>{t('invite.title')}</h2>
          <p>{t('invite.text', { team: preview.workspace_name, role: t(`invite.role.${preview.role === 'owner' ? 'admin' : preview.role}` as never) })}</p>
          {preview.email && <p className="muted">{t('invite.forEmail', { email: preview.email })}</p>}
          {loggedIn ? (
            <button type="button" className="button primary" disabled={busy} onClick={() => void join()}>
              {busy ? t('invite.joining') : t('invite.join')}
            </button>
          ) : preview.signup_allowed ? (
            <form onSubmit={signup} style={{ display: 'flex', flexDirection: 'column', gap: '8px', width: '100%' }}>
              <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} readOnly={!!preview.email} placeholder={t('app.loginEmail')} aria-label={t('app.loginEmail')} autoComplete="username" required />
              <input type="text" value={name} onChange={(e) => setName(e.target.value)} placeholder={t('invite.name')} aria-label={t('invite.name')} autoComplete="name" />
              <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={t('invite.passwordHint')} aria-label={t('app.loginPassword')} autoComplete="new-password" required minLength={10} />
              <button type="submit" className="button primary" disabled={busy || !email.trim() || password.length < 10}>
                {busy ? t('invite.joining') : t('invite.signup')}
              </button>
            </form>
          ) : (
            <p className="muted">{t('invite.noSignup')}</p>
          )}
          {!loggedIn && (
            <button type="button" className="button" onClick={onLogin}>
              {t('invite.haveAccount')}
            </button>
          )}
          {error && <p className="error">{error}</p>}
        </>,
      )}
    </>
  )
}
