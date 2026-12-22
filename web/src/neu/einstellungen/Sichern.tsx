// Bereich „Sichern“: Stand der letzten Sicherung, Jetzt sichern, Einrichtung, Zeitplan, Wiederherstellen aus einer Datei.
import { useEffect, useRef, useState } from 'react'
import { errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { backupRun, getSchedule, importBackup, putSchedule } from './netz2.ts'
import { backupLoadError, BackupPassword, Drive, useBackup } from './Drive.tsx'
import { backupSentence, clock, inLocalTime, lastGoodBackup, minutes } from './format.ts'
import { Row } from './Regler.tsx'
import type { ImportJob, ImportReport, ScheduleSlot, Schedules } from './s2-typen.ts'
import type { SettingsApi } from './daten.ts'
import { canMerge, importError, leftOut, previewImport, waitForImport } from './zusammenfuehren.ts'

/** Zeitplan der Sicherung; eigener Regler, damit die Suche „backup“ ihn zeigt. */
export function BackupSchedule({ c }: { c: SettingsApi }) {
  const [data, setData] = useState<Schedules | null>(null)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => {
    let active = true
    getSchedule().then((s) => active && setData(s), (e: unknown) => active && setError(e))
    return () => {
      active = false
    }
  }, [])
  const change = async (patch: Partial<ScheduleSlot>) => {
    if (!data) return
    const next = inLocalTime({ ...data, backup: { ...data.backup, ...patch } })
    setData(next)
    try {
      setData(await putSchedule(next))
      setError(null)
    } catch (e) {
      setError(e)
    }
  }
  if (!data) return error ? <p className="hint warn" role="alert">{backupLoadError(error)}</p> : <p className="hint">{text('kern.loading')}</p>
  const slot = data.backup
  return (
    <Row c={c} id="backup.schedule" label="einstellungen.backup.schedule" hint="einstellungen.backup.schedule.hint" wide>
      <div className="choice" role="radiogroup" aria-labelledby="l-backup.schedule">
        {([['off', 'einstellungen.backup.off'], ['daily', 'einstellungen.backup.daily'], ['weekly', 'einstellungen.backup.weekly']] as const).map(([v, label]) => {
          const on = v === 'off' ? !slot.enabled : slot.enabled && slot.every === v
          return (
            <button key={v} type="button" role="radio" aria-checked={on} onClick={() => change(v === 'off' ? { enabled: false } : { enabled: true, every: v })}>
              {text(label)}
            </button>
          )
        })}
      </div>
      {slot.enabled && (
        <div className="actions">
          <input type="time" className="field-input" aria-label={text('einstellungen.backup.time')} value={clock(slot.minute)} onChange={(e) => e.target.value && change({ minute: minutes(e.target.value) })} />
          {slot.every === 'weekly' && (
            <select className="field-input" aria-label={text('einstellungen.backup.weekday')} value={slot.weekday} onChange={(e) => change({ weekday: Number(e.target.value) })}>
              {[0, 1, 2, 3, 4, 5, 6].map((d) => (
                <option key={d} value={d}>{new Date(2026, 0, 5 + d).toLocaleDateString(undefined, { weekday: 'long' })}</option>
              ))}
            </select>
          )}
        </div>
      )}
      {error !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.saving'), error)}</p>}
    </Row>
  )
}

export default function Sichern({ c }: { c: SettingsApi }) {
  const { status, error, reload } = useBackup()
  const [failed, setFailed] = useState<unknown>(null)

  const run = async () => {
    try {
      await backupRun()
      setFailed(null)
    } catch (e) {
      setFailed(e)
    }
    await reload()
  }

  if (!status) return error ? <p className="hint warn" role="alert">{backupLoadError(error)}</p> : <p className="hint">{text('kern.loading')}</p>
  const missing = [!status.restic && 'restic', !status.rclone && 'rclone'].filter((x): x is string => !!x)
  const ready = status.drive_connected && status.password_set && missing.length === 0
  const lastGood = lastGoodBackup(status)
  return (
    <>
      <ul className="sentences">
        <li className={!status.running && status.last?.ok === false ? 'warn' : undefined}>{status.running ? text('einstellungen.backup.running') : backupSentence(status)}</li>
        {!status.running && lastGood && <li>{lastGood}</li>}
        {missing.length > 0 && <li className="warn">{text('einstellungen.backup.tools', { tools: missing.join(', ') })}</li>}
        {missing.length === 0 && !ready && <li className="warn">{text('einstellungen.backup.not_ready')}</li>}
      </ul>
      <div className="actions">
        <button type="button" className="link strong" disabled={status.running || !ready} onClick={run}>{text('einstellungen.backup.now')}</button>
      </div>
      {failed !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.backup.saving'), failed)}</p>}
      <section className="group">
        <h2>{text('einstellungen.drive.title')}</h2>
        <Drive status={status} reload={reload} />
      </section>
      <section className="group">
        <h2>{text('einstellungen.password.title')}</h2>
        <BackupPassword status={status} reload={reload} />
      </section>
      <section className="group">
        <h2>{text('einstellungen.backup.schedule')}</h2>
        <BackupSchedule c={c} />
      </section>
      <section className="group">
        <h2>{text('einstellungen.backup.restore')}</h2>
        <Restore />
      </section>
    </>
  )
}

/** Wiederherstellen aus einer Sicherungsdatei: erst prüfen, dann zusammenführen und auf das Ergebnis warten. */
function Restore() {
  const input = useRef<HTMLInputElement>(null)
  const [file, setFile] = useState<File | null>(null)
  const [report, setReport] = useState<ImportReport | null>(null)
  const [job, setJob] = useState<ImportJob | null>(null)
  const [busy, setBusy] = useState<'check' | 'merge' | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  const check = async (f: File) => {
    setFile(f)
    setReport(null)
    setJob(null)
    setProblem(null)
    setBusy('check')
    try {
      setReport(await previewImport(f))
    } catch (e) {
      setProblem(importError(e))
    }
    setBusy(null)
  }
  const restore = async () => {
    if (!file) return
    setBusy('merge')
    setProblem(null)
    let started: ImportJob | null = null
    try {
      started = await importBackup<ImportJob>(file, false)
      const done = await waitForImport(started, setJob, () => mounted.current)
      setJob(done)
      if (done.status === 'failed') setProblem(importError(new Error(done.error ?? '')))
    } catch (e) {
      // Ist der Auftrag schon gestartet, läuft er auf dem Server weiter.
      setProblem(started ? text('einstellungen.backup.lost') : importError(e))
    }
    setReport(null)
    setBusy(null)
    if (input.current) input.current.value = ''
  }

  const result = job?.status === 'done' ? job.report : null
  return (
    <div className="fonts">
      <p className="hint">{text('einstellungen.backup.restore_hint')}</p>
      <label className="upload">
        <span className="label">{text('einstellungen.backup.file')}</span>
        <input ref={input} type="file" accept=".db,.sqlite,.sqlite3,application/octet-stream" disabled={busy !== null} onChange={(e) => e.target.files?.[0] && void check(e.target.files[0])} />
      </label>
      {busy === 'check' && <p role="status">{text('einstellungen.backup.checking')}</p>}
      {report && busy !== 'merge' && (
        <>
          <p>{text('einstellungen.backup.report', { create: report.create, update: report.update, same: report.unchanged })}</p>
          {leftOut(report).map((line) => <p key={line} className="hint warn">{line}</p>)}
          {canMerge(report) ? (
            <div className="actions">
              <button type="button" className="link strong" onClick={restore}>{text('einstellungen.backup.restore_now')}</button>
            </div>
          ) : (
            <p className="quiet">{text('einstellungen.backup.nothing_new')}</p>
          )}
        </>
      )}
      {busy === 'merge' && (
        <p role="status">
          {text('einstellungen.backup.merging')}
          {job?.report && job.report.total > 0 && ` ${text('einstellungen.backup.progress', { done: job.report.done, total: job.report.total })}`}
        </p>
      )}
      {result && (
        <>
          <p role="status">{text('einstellungen.backup.restored')} {text('einstellungen.backup.report', { create: result.create, update: result.update, same: result.unchanged })}</p>
          {leftOut(result).map((line) => <p key={line} className="hint warn">{line}</p>)}
        </>
      )}
      {problem && <p className="hint warn" role="alert">{problem}</p>}
    </div>
  )
}
