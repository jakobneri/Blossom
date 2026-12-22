// Einrichtung der Sicherung: Google Drive verbinden und trennen, Passwort für die Verschlüsselung setzen.
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text, type TextKey } from '../texte/index.ts'
import { backupStatus, disconnectDrive, DRIVE_CONSENT, setBackupPassword } from './netz2.ts'
import type { BackupStatus } from './s2-typen.ts'

const POLL_MS = 3000
const MIN_PASSWORD = 12

export interface Backup {
  status: BackupStatus | null
  error: unknown
  reload(): Promise<void>
}

/** Stand der Sicherung. Lädt neu, wenn das Fenster wieder vorn ist (Rückkehr von Google), und alle paar Sekunden, solange eine Sicherung läuft. */
export function useBackup(): Backup {
  const [status, setStatus] = useState<BackupStatus | null>(null)
  const [error, setError] = useState<unknown>(null)
  const reload = useCallback(async () => {
    try {
      setStatus(await backupStatus())
      setError(null)
    } catch (e) {
      setError(e)
    }
  }, [])
  useEffect(() => {
    void reload()
    const back = () => void reload()
    addEventListener('focus', back)
    return () => removeEventListener('focus', back)
  }, [reload])
  const running = status?.running ?? false
  useEffect(() => {
    if (!running) return
    const timer = setInterval(() => void reload(), POLL_MS)
    return () => clearInterval(timer)
  }, [running, reload])
  return { status, error, reload }
}

/** Die Sicherung verwaltet nur ein Admin des Servers; für alle anderen antwortet er mit 401. */
export const backupLoadError = (error: unknown): string =>
  error instanceof ApiError && error.status === 401 ? text('einstellungen.backup.admin_only') : errorText(text('kern.load'), error)

/** Beides zusammen, für die Suche nach „drive“ oder „passwort“. */
export function BackupSetup() {
  const backup = useBackup()
  if (!backup.status) return backup.error ? <p className="hint warn" role="alert">{backupLoadError(backup.error)}</p> : <p className="hint">{text('kern.loading')}</p>
  return (
    <>
      <Drive status={backup.status} reload={backup.reload} />
      <BackupPassword status={backup.status} reload={backup.reload} />
    </>
  )
}

interface Props {
  status: BackupStatus
  reload(): Promise<void>
}

export function Drive({ status, reload }: Props) {
  const [asking, setAsking] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const disconnect = async () => {
    setAsking(false)
    try {
      await disconnectDrive()
      setError(null)
    } catch (e) {
      setError(e)
    }
    await reload()
  }
  return (
    <div>
      <p>
        {status.drive_connected
          ? status.drive_account
            ? text('einstellungen.drive.connected_as', { account: status.drive_account })
            : text('einstellungen.drive.connected')
          : text('einstellungen.drive.not_connected')}
      </p>
      {status.last?.reconnect && <p className="hint warn">{text('einstellungen.drive.reconnect')}</p>}
      {!status.drive_available && <p className="hint warn">{text('einstellungen.drive.no_google')}</p>}
      <div className="actions">
        {status.drive_available && (
          // Neuer Tab: Der Server leitet nach der Einwilligung auf die alten Einstellungen um.
          <a className="link strong" href={DRIVE_CONSENT} target="_blank" rel="noopener">
            {text(status.drive_connected ? 'einstellungen.drive.switch' : 'einstellungen.drive.connect')}
          </a>
        )}
        {status.drive_connected && (
          <button type="button" className="link" onClick={() => setAsking(true)}>{text('einstellungen.drive.disconnect')}</button>
        )}
      </div>
      {asking && (
        <div className="confirm" role="alertdialog" aria-label={text('einstellungen.drive.disconnect_ask')}>
          <p>{text('einstellungen.drive.disconnect_ask')} {text('einstellungen.drive.disconnect_after')}</p>
          <div className="actions">
            <button type="button" className="link strong" onClick={disconnect}>{text('einstellungen.drive.disconnect')}</button>
            <button type="button" className="link" onClick={() => setAsking(false)}>{text('einstellungen.cancel')}</button>
          </div>
        </div>
      )}
      {error !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.drive.disconnecting'), error)}</p>}
      <p className="hint">{text('einstellungen.drive.hint')}</p>
      {status.drive_available && <p className="hint">{text('einstellungen.drive.tab')} {text('einstellungen.drive.testing')}</p>}
    </div>
  )
}

const REASONS: Record<string, TextKey> = {
  already_set: 'einstellungen.password.err.already_set',
  invalid: 'einstellungen.password.err.invalid',
  not_writable: 'einstellungen.password.err.not_writable',
}

function passwordError(error: unknown): string {
  const key = error instanceof ApiError ? REASONS[String(error.body.error)] : undefined
  const action = text('einstellungen.password.setting')
  return key ? text('kern.failed', { action, reason: text(key) }) : errorText(action, error)
}

/** Die Eingaben bleiben im Formular und kommen nie in den Zustand der Seite; nach dem Setzen sind sie leer. */
export function BackupPassword({ status, reload }: Props) {
  const form = useRef<HTMLFormElement>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    const data = new FormData(e.currentTarget)
    const password = String(data.get('password') ?? '')
    if (password !== String(data.get('repeat') ?? '')) return setProblem(text('einstellungen.password.differs'))
    setBusy(true)
    setProblem(null)
    try {
      await setBackupPassword(password)
      form.current?.reset()
    } catch (err) {
      setProblem(passwordError(err))
    }
    setBusy(false)
    await reload()
  }

  return (
    <div>
      {status.password_set ? (
        <p>{text('einstellungen.password.set')}</p>
      ) : (
        <form ref={form} className="password" onSubmit={submit}>
          <p className="warn">{text('einstellungen.password.help')}</p>
          <label className="inline">
            <span className="label">{text('einstellungen.password.new')}</span>
            <input className="field-input" type="password" name="password" autoComplete="new-password" minLength={MIN_PASSWORD} required />
          </label>
          <label className="inline">
            <span className="label">{text('einstellungen.password.repeat')}</span>
            <input className="field-input" type="password" name="repeat" autoComplete="new-password" required />
          </label>
          <div className="actions">
            <button type="submit" className="link strong" disabled={busy}>{text('einstellungen.password.save')}</button>
          </div>
        </form>
      )}
      {problem && <p className="hint warn" role="alert">{problem}</p>}
    </div>
  )
}
