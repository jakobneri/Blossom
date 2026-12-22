// Bereich „Sichern“, Teil Import: Einträge aus einer Obsidian-ZIP oder von einem anderen Blossom-Server übernehmen.
// Erst prüfen, dann übernehmen. Ein zweiter Import legt keine Duplikate an (der Server erkennt, was schon da ist).
import { useEffect, useRef, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { importServer, importVault } from './netz3.ts'
import type { ImportJob, ImportReport } from './s3-typen.ts'
import { waitForImport } from './zusammenfuehren.ts'

type Source = 'vault' | 'server'
const MAX_FILE = 128 * 1024 * 1024

const folderFor = (name: string) => `Import/${name.replace(/\.zip$/i, '').replace(/^https?:\/\//i, '').split('/')[0]}`

function reasonText(error: unknown): string {
  const action = text('einstellungen.import.action')
  if (error instanceof ApiError && error.status === 413) return text('kern.failed', { action, reason: text('einstellungen.import.err.large') })
  if (error instanceof ApiError && error.status === 422) return text('kern.failed', { action, reason: error.body.message ?? text('einstellungen.import.err.input') })
  return errorText(action, error)
}

function Report({ r }: { r: ImportReport }) {
  const skipped = (r.attachments_skipped ?? 0) + (r.hidden_skipped ?? 0) + (r.unreadable_skipped ?? 0)
  return (
    <>
      <p>{text('einstellungen.import.report', { create: r.create, update: r.update, same: r.unchanged })}</p>
      {r.local_edit > 0 && <p className="hint warn">{text('einstellungen.backup.local_edit', { count: r.local_edit })}</p>}
      {r.local_delete > 0 && <p className="hint warn">{text('einstellungen.backup.local_delete', { count: r.local_delete })}</p>}
      {r.failed > 0 && <p className="hint warn">{text('einstellungen.backup.not_readable', { count: r.failed })}</p>}
      {skipped > 0 && <p className="hint">{text('einstellungen.import.skipped', { count: skipped })}</p>}
    </>
  )
}

export default function Import() {
  const input = useRef<HTMLInputElement>(null)
  const [source, setSource] = useState<Source>('vault')
  const [file, setFile] = useState<File | null>(null)
  const [url, setUrl] = useState('')
  const [token, setToken] = useState('')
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

  const clear = () => {
    setReport(null)
    setJob(null)
    setProblem(null)
  }
  const pick = (next: Source) => {
    setSource(next)
    setFile(null)
    clear()
  }
  const folder = source === 'vault' ? folderFor(file?.name ?? 'Datei') : folderFor(url.trim())
  const ready = source === 'vault' ? file !== null : url.trim() !== '' && token.trim() !== ''

  const check = async () => {
    clear()
    setBusy('check')
    try {
      if (source === 'vault') {
        if (file!.size > MAX_FILE) throw new ApiError(413, {})
        setReport(await importVault<ImportReport>(file!, folder, true))
      } else {
        setReport(await importServer<ImportReport>({ url: url.trim(), token: token.trim(), folder }, true))
      }
    } catch (e) {
      setProblem(reasonText(e))
    }
    setBusy(null)
  }
  const merge = async () => {
    setBusy('merge')
    setProblem(null)
    let started: ImportJob | null = null
    try {
      started = source === 'vault' ? await importVault<ImportJob>(file!, folder, false) : await importServer<ImportJob>({ url: url.trim(), token: token.trim(), folder }, false)
      const done = await waitForImport(started, setJob, () => mounted.current)
      setJob(done)
      if (done.status === 'failed') setProblem(reasonText(new Error(done.error ?? '')))
    } catch (e) {
      // Ist der Auftrag schon gestartet, läuft er auf dem Server weiter.
      setProblem(started ? text('einstellungen.backup.lost') : reasonText(e))
    }
    setReport(null)
    setBusy(null)
    setToken('')
    if (input.current) input.current.value = ''
  }

  const result = job?.status === 'done' ? job.report : null
  return (
    <div className="fonts">
      <div className="choice" role="radiogroup" aria-label={text('einstellungen.import.source')}>
        {(['vault', 'server'] as const).map((s) => (
          <button key={s} type="button" role="radio" aria-checked={source === s} disabled={busy !== null} onClick={() => pick(s)}>
            {text(`einstellungen.import.${s}`)}
          </button>
        ))}
      </div>
      <p className="hint">{text(source === 'vault' ? 'einstellungen.import.vault.hint' : 'einstellungen.import.server.hint')}</p>
      {source === 'vault' ? (
        <label className="upload">
          <span className="label">{text('einstellungen.import.file')}</span>
          <input ref={input} type="file" accept=".zip,application/zip" disabled={busy !== null}
            onChange={(e) => { setFile(e.target.files?.[0] ?? null); clear() }} />
        </label>
      ) : (
        <>
          <label className="upload">
            <span className="label">{text('einstellungen.import.url')}</span>
            <input type="url" value={url} placeholder="https://" disabled={busy !== null} onChange={(e) => { setUrl(e.target.value); clear() }} />
          </label>
          <label className="upload">
            <span className="label">{text('einstellungen.import.token')}</span>
            <input type="password" autoComplete="off" value={token} disabled={busy !== null} onChange={(e) => { setToken(e.target.value); clear() }} />
          </label>
          <p className="hint">{text('einstellungen.import.token.hint')}</p>
        </>
      )}
      {ready && !report && !result && (
        <div className="actions">
          <button type="button" className="link strong" disabled={busy !== null} onClick={check}>{text('einstellungen.import.check')}</button>
        </div>
      )}
      {busy === 'check' && <p role="status">{text('einstellungen.backup.checking')}</p>}
      {report && busy !== 'merge' && (
        <>
          <Report r={report} />
          {report.create + report.update > 0 ? (
            <div className="actions">
              <button type="button" className="link strong" onClick={merge}>{text('einstellungen.import.now')}</button>
            </div>
          ) : (
            <p className="quiet">{text('einstellungen.backup.nothing_new')}</p>
          )}
        </>
      )}
      {busy === 'merge' && (
        <p role="status">
          {text('einstellungen.import.running')}
          {job?.report && job.report.total > 0 && ` ${text('einstellungen.backup.progress', { done: job.report.done, total: job.report.total })}`}
        </p>
      )}
      {result && (
        <>
          <p role="status">{text('einstellungen.import.done')}</p>
          <Report r={result} />
        </>
      )}
      {problem && <p className="hint warn" role="alert">{problem}</p>}
    </div>
  )
}
