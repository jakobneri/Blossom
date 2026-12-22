// Bereich „Server“, Teil Update: welche Version läuft, ob eine neuere da ist, und das Aktualisieren.
import { useEffect, useState } from 'react'
import { errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { loadHealth } from './Server.tsx'
import { applyUpdate, updateStatus } from './netz3.ts'
import type { UpdateStatus } from './s3-typen.ts'

const WAIT_MS = 10 * 60_000
const POLL_MS = 3000

export default function Update() {
  const [st, setSt] = useState<UpdateStatus | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [failed, setFailed] = useState<unknown>(null)
  const [sure, setSure] = useState(false)
  const [busy, setBusy] = useState(false)
  const [applying, setApplying] = useState(false)
  const [late, setLate] = useState(false)

  const load = async (refresh = false) => {
    try {
      setSt(await updateStatus(refresh))
      setError(null)
    } catch (e) {
      setError(e)
    }
  }
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void load()
  }, [])

  // Nach dem Anstoßen nur so lange fragen, bis der Server mit der neuen Version antwortet.
  const target = st?.latest?.version
  useEffect(() => {
    if (!applying || !target) return
    const started = Date.now()
    const timer = setInterval(() => {
      if (Date.now() - started > WAIT_MS) {
        setApplying(false)
        setLate(true)
        return
      }
      loadHealth().then((h) => h.version === target && location.reload(), () => undefined)
    }, POLL_MS)
    return () => clearInterval(timer)
  }, [applying, target])

  if (!st) return error ? <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p> : <p className="hint">{text('kern.loading')}</p>
  const command = st.docker ? 'docker compose pull && docker compose up -d' : `sudo ./deploy/update.sh server-v${st.latest?.version ?? ''}`
  return (
    <div className="fonts">
      <ul className="sentences">
        <li>{text('einstellungen.update.current', { version: st.current })}</li>
        {st.check_enabled && st.latest && !st.update_available && !st.error && <li>{text('einstellungen.update.latest')}</li>}
        {st.check_enabled && st.update_available && st.latest && <li>{text('einstellungen.update.available', { version: st.latest.version })}</li>}
        {!st.check_enabled && <li className="quiet">{text('einstellungen.update.off')}</li>}
        {st.error && <li className="warn">{text('einstellungen.update.failed', { reason: st.error })}</li>}
        {st.auto_last && <li className="quiet">{text('einstellungen.update.auto', { time: new Date(st.auto_last.at).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' }), message: st.auto_last.message })}</li>}
      </ul>
      {st.update_available && st.latest && st.mode !== 'manual' && !applying && (
        <div className="actions">
          {sure ? (
            <>
              <span>{text('einstellungen.update.sure')}</span>
              <button type="button" className="link strong" onClick={async () => {
                setFailed(null)
                setLate(false)
                try {
                  await applyUpdate()
                  setApplying(true)
                } catch (e) {
                  setFailed(e)
                }
                setSure(false)
              }}>{text('einstellungen.update.apply')}</button>
              <button type="button" className="link" onClick={() => setSure(false)}>{text('einstellungen.cancel')}</button>
            </>
          ) : (
            <button type="button" className="link strong" onClick={() => setSure(true)}>{text('einstellungen.update.apply')}</button>
          )}
        </div>
      )}
      {st.update_available && st.mode === 'manual' && (
        <>
          <p className="hint">{text(st.docker ? 'einstellungen.update.manual.docker' : 'einstellungen.update.manual.host')}</p>
          <pre className="code">{command}</pre>
        </>
      )}
      {applying && <p role="status">{text('einstellungen.update.applying')}</p>}
      {late && <p className="hint warn" role="alert">{text('einstellungen.update.late')}</p>}
      {failed !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.update.action'), failed)}</p>}
      {st.check_enabled && (
        <div className="actions">
          <button type="button" className="link" disabled={busy || applying} onClick={async () => { setBusy(true); await load(true); setBusy(false) }}>{text('einstellungen.update.check')}</button>
        </div>
      )}
    </div>
  )
}
