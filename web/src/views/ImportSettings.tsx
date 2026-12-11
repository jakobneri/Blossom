import { useEffect, useRef, useState } from 'react'
import { api, formatTime, type ImportJob, type ImportReport, type ImportStatus } from '../api.ts'
import { useI18n, type TranslationKey } from '../i18n.tsx'

type Source = 'vault' | 'blossom' | 'backup'

const STATUSES: ImportStatus[] = ['create', 'update', 'unchanged', 'local_edit', 'local_delete', 'failed']

/** Einstellungen → Import (ADR 0022): ZIP wählen, Vorschau, Import, Fortschritt. */
export default function ImportSettings() {
  const { locale, t } = useI18n()
  const fileRef = useRef<HTMLInputElement>(null)
  const [source, setSource] = useState<Source>('vault')
  const [file, setFile] = useState<File | null>(null)
  const [url, setUrl] = useState('')
  const [token, setToken] = useState('')
  const [folder, setFolder] = useState('')
  const [preview, setPreview] = useState<ImportReport | null>(null)
  const [job, setJob] = useState<ImportJob | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [history, setHistory] = useState<ImportJob[]>([])

  const loadHistory = () => {
    api.importJobs().then(setHistory).catch(() => undefined)
  }
  useEffect(loadHistory, [])

  // Fortschritt abfragen, solange der Auftrag läuft (kein Dauer-Polling im Leerlauf).
  useEffect(() => {
    if (!job || job.status !== 'running') return
    const timer = setTimeout(() => {
      api
        .importJob(job.id)
        .then((j) => {
          setJob(j)
          if (j.status !== 'running') loadHistory()
        })
        .catch((e: Error) => setError(e.message))
    }, 1000)
    return () => clearTimeout(timer)
  }, [job])

  const reset = () => {
    setPreview(null)
    setJob(null)
    setError('')
  }

  const pickSource = (next: Source) => {
    setSource(next)
    setFile(null)
    setFolder('')
    reset()
  }

  const changeUrl = (value: string) => {
    setUrl(value)
    reset()
    const host = value.replace(/^https?:\/\//i, '').split('/')[0]
    setFolder(host ? `Import/${host}` : '')
  }

  const pick = (f: File | null) => {
    setFile(f)
    setPreview(null)
    setJob(null)
    setError('')
    if (f) setFolder(source === 'backup' ? '' : `Import/${f.name.replace(/\.(zip|db)$/i, '')}`)
  }

  const guard = async (fn: () => Promise<void>) => {
    setBusy(true)
    setError('')
    try {
      await fn()
    } catch (e) {
      const err = e as { status?: number; message?: string }
      setError(err.status === 413 ? t('import.tooLarge') : (err.message ?? String(e)))
    } finally {
      setBusy(false)
    }
  }

  const ready = source !== 'blossom' ? file !== null : url.trim() !== '' && token.trim() !== ''
  const remote = () => ({ url: url.trim(), token: token.trim(), folder: folder.trim() })
  const runPreview = () =>
    guard(async () =>
      setPreview(
        source === 'blossom'
          ? await api.previewBlossom(remote())
          : source === 'vault'
            ? await api.previewVault(file as File, folder.trim())
            : await api.previewBackup(file as File, folder.trim()),
      ),
    )
  const runImport = () =>
    guard(async () => {
      setJob(
        source === 'blossom'
          ? await api.importBlossom(remote())
          : source === 'vault'
            ? await api.importVault(file as File, folder.trim())
            : await api.importBackup(file as File, folder.trim()),
      )
      setPreview(null)
    })

  const report = job?.report ?? null
  const running = job?.status === 'running'

  return (
    <section className="card">
      <h3>{t('import.title')}</h3>
      <p className="muted">{t('import.desc')}</p>
      <div className="tabs" role="group" aria-label={t('import.source')}>
        <button type="button" className={source === 'vault' ? 'active' : ''} aria-pressed={source === 'vault'} onClick={() => pickSource('vault')}>
          {t('import.sourceVault')}
        </button>
        <button type="button" className={source === 'backup' ? 'active' : ''} aria-pressed={source === 'backup'} onClick={() => pickSource('backup')}>
          {t('import.sourceBackup')}
        </button>
        <button type="button" className={source === 'blossom' ? 'active' : ''} aria-pressed={source === 'blossom'} onClick={() => pickSource('blossom')}>
          {t('import.sourceBlossom')}
        </button>
      </div>
      {source !== 'blossom' ? (
        <>
          <p className="muted">{source === 'vault' ? t('import.help') : t('import.backupHelp')}</p>
          <div className="row">
            <button className="button" disabled={busy || running} onClick={() => fileRef.current?.click()}>
              {t('import.chooseFile')}
            </button>
            <input
              ref={fileRef}
              type="file"
              accept={source === 'vault' ? '.zip,application/zip' : '.db,.sqlite,.sqlite3,application/octet-stream'}
              hidden
              onChange={(e) => {
                pick(e.target.files?.[0] ?? null)
                e.target.value = ''
              }}
            />
            <small className="muted">
              {file ? `${file.name} (${(file.size / 1048576).toFixed(1)} MB)` : t(source === 'vault' ? 'import.file' : 'import.fileBackup')}
            </small>
          </div>
        </>
      ) : (
        <>
          <p className="muted">{t('import.blossomHelp')}</p>
          <label className="field">
            <span>{t('import.url')}</span>
            <input value={url} placeholder="https://blossom.example.org" disabled={busy || running} onChange={(e) => changeUrl(e.target.value)} />
          </label>
          <label className="field">
            <span>{t('import.token')}</span>
            <input
              type="password"
              autoComplete="off"
              value={token}
              disabled={busy || running}
              onChange={(e) => {
                setToken(e.target.value)
                reset()
              }}
            />
            <small className="muted">{t('import.tokenHelp')}</small>
          </label>
        </>
      )}
      {ready && (
        <>
          <label className="field">
            <span>{t('import.folder')}</span>
            <input value={folder} disabled={busy || running} onChange={(e) => setFolder(e.target.value)} />
            <small className="muted">{t('import.folderHelp')}</small>
          </label>
          <div className="row">
            <button className="button" disabled={busy || running} onClick={runPreview}>
              {busy && !running ? t('import.working') : t('import.preview')}
            </button>
            {preview && preview.total > 0 && (
              <button className="button primary" disabled={busy || running} onClick={runImport}>
                {t('import.run')}
              </button>
            )}
          </div>
        </>
      )}
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {preview && <Report report={preview} title={t('import.previewTitle', { total: preview.total })} />}
      {job && (
        <>
          {running && report && (
            <p className="muted">{t('import.progress', { done: report.done, total: report.total })}</p>
          )}
          {running && !report && <p className="muted">{t('import.working')}</p>}
          {job.status === 'failed' && (
            <p className="banner warn" role="alert">
              {t('import.failedTitle')}: {job.error}
            </p>
          )}
          {report && (
            <Report report={report} title={job.status === 'done' ? t('import.doneTitle') : t('import.working')} />
          )}
        </>
      )}
      {history.length > 0 && (
        <details>
          <summary>{t('import.history')}</summary>
          <ul className="plain">
            {history.map((j) => (
              <li key={j.id}>
                {formatTime(j.created_at, locale)} · {j.status}
                {j.report && ` · ${j.report.create} ${t('import.create')}, ${j.report.update} ${t('import.update')}`}
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  )
}

function Report({ report, title }: { report: ImportReport; title: string }) {
  const { t } = useI18n()
  const extra: [TranslationKey, number][] = [
    ['import.attachments', report.attachments_skipped],
    ['import.hidden', report.hidden_skipped],
    ['import.unreadable', report.unreadable_skipped],
  ]
  return (
    <div className="import-report">
      <h4>{title}</h4>
      {report.total === 0 ? (
        <p className="muted">{t('import.nothing')}</p>
      ) : (
        <dl className="facts">
          {report.knowledge > 0 && (
            <>
              <dt>{t('import.knowledge')}</dt>
              <dd>{report.knowledge}</dd>
            </>
          )}
          {STATUSES.filter((s) => report[s] > 0).map((s) => (
            <div key={s} style={{ display: 'contents' }}>
              <dt>{t(`import.${s}` as TranslationKey)}</dt>
              <dd className={s === 'failed' ? 'warn' : undefined}>{report[s]}</dd>
            </div>
          ))}
          {extra
            .filter(([, n]) => n > 0)
            .map(([key, n]) => (
              <div key={key} style={{ display: 'contents' }}>
                <dt>{t(key)}</dt>
                <dd>{n}</dd>
              </div>
            ))}
        </dl>
      )}
      {report.errors.length > 0 && (
        <ul className="plain">
          {report.errors.map((e) => (
            <li key={e}>
              <small className="warn">{e}</small>
            </li>
          ))}
        </ul>
      )}
      {report.items.length > 0 && (
        <details>
          <summary>{report.items.length}</summary>
          <ul className="plain">
            {report.items.map((i) => (
              <li key={i.path + i.status}>
                <small>
                  {t(`import.${i.status}` as TranslationKey)} · {i.path}
                </small>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  )
}
