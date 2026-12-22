import { useEffect, useMemo, useState } from 'react'
import { api, formatTime, type AuditEntry, type BackupStatus, type Client, type Health, type MergeSuggestion, type Schedules, type ScheduleSlot, type UpdateStatus } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps } from '../router.ts'
import { LogoutIcon } from '../components/Icons.tsx'
import ImportSettings from './ImportSettings.tsx'
import { useSettings } from '../settings.tsx'

export default function SettingsView() {
  const { t } = useI18n()
  return (
    <section className="page settings">
      <header className="page-head">
        <h2>{t('settings.title')}</h2>
        <button
          className="button"
          data-tip={t('settings.logoutTip')}
          data-tip-pos="bottom-end"
          onClick={async () => {
            await api.logout().catch(() => undefined)
            location.href = '/'
          }}
        >
          <LogoutIcon size={14} />
          <span>{t('settings.logout')}</span>
        </button>
      </header>
      <LanguageCard />
      <InterfaceCard />
      <Status />
      <UpdateCard />
      <ScheduleCard />
      <BackupCard />
      <Clients />
      <Suggestions />
      <Audit />
      <ImportSettings />
      <section className="card">
        <h3>{t('settings.teamsTitle')}</h3>
        <p className="muted">{t('settings.teamsHint')}</p>
        <a className="button small" {...linkProps({ page: 'teams' })}>
          {t('settings.teamsLink')}
        </a>
      </section>

      <section className="card">
        <h3>{t('settings.importExportTitle')}</h3>
        <p className="muted">{t('settings.importExportDesc')}</p>
      </section>
    </section>
  )
}

function InterfaceCard() {
  const { t } = useI18n()
  const { values, loaded, preview, save } = useSettings()
  const [busy, setBusy] = useState(false)
  const enabled = (values.ui as { neu_enabled?: boolean }).neu_enabled
  // Ältere Server kennen den Schalter nicht.
  if (!loaded || enabled === undefined) return null
  const choose = async (next: boolean) => {
    setBusy(true)
    preview('ui.neu_enabled', next)
    await save()
    if (next) location.assign('/neu')
    else setBusy(false)
  }
  return (
    <section className="card">
      <h3>{t('settings.interfaceTitle')}</h3>
      <p className="muted">{t('settings.interfaceDesc')}</p>
      <div className="tabs" role="group" aria-label={t('settings.interfaceTitle')}>
        <button type="button" className={enabled ? 'active' : ''} aria-pressed={enabled} disabled={busy} onClick={() => choose(true)}>
          {t('settings.interfaceNew')}
        </button>
        <button type="button" className={enabled ? '' : 'active'} aria-pressed={!enabled} disabled={busy} onClick={() => choose(false)}>
          {t('settings.interfaceOld')}
        </button>
      </div>
    </section>
  )
}

function LanguageCard() {
  const { locale, setLocale, t } = useI18n()
  return (
    <section className="card">
      <h3>{t('settings.langTitle')}</h3>
      <p className="muted">{t('settings.langDesc')}</p>
      <div className="tabs" role="group" aria-label={t('common.language')}>
        <button
          type="button"
          className={locale === 'de' ? 'active' : ''}
          aria-pressed={locale === 'de'}
          data-tip={t('settings.langDeTip')}
          onClick={() => setLocale('de')}
        >
          {t('common.german')} (DE)
        </button>
        <button
          type="button"
          className={locale === 'en' ? 'active' : ''}
          aria-pressed={locale === 'en'}
          data-tip={t('settings.langEnTip')}
          onClick={() => setLocale('en')}
        >
          {t('common.english')} (EN)
        </button>
      </div>
    </section>
  )
}

function UpdateCard() {
  const { t, locale } = useI18n()
  const [st, setSt] = useState<UpdateStatus | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [applying, setApplying] = useState(false)
  const load = (refresh = false) =>
    api
      .update(refresh)
      .then(setSt)
      .catch(() => setSt(null))
  useEffect(() => {
    void load()
  }, [])
  // Nach dem Anstoßen auf den neuen Container warten (nur dann Anfragen), dann neu laden.
  useEffect(() => {
    if (!applying || !st?.latest) return
    const target = st.latest.version
    const started = Date.now()
    const id = setInterval(() => {
      if (Date.now() - started > 10 * 60_000) {
        setApplying(false)
        setError(t('update.timeout'))
        return
      }
      api
        .health()
        .then((h) => h.version === target && location.reload())
        .catch(() => undefined)
    }, 3000)
    return () => clearInterval(id)
  }, [applying, st?.latest, t])
  if (!st) return null
  const cmd = st.docker ? 'docker compose pull && docker compose up -d' : 'sudo ./deploy/update.sh server-v' + (st.latest?.version ?? '')
  return (
    <section className="card">
      <h3>{t('update.title')}</h3>
      <dl className="facts">
        <dt>{t('update.installed')}</dt>
        <dd>{st.current}</dd>
        {st.check_enabled && (
          <>
            <dt>{t('update.latest')}</dt>
            <dd>{st.latest ? st.latest.version : t('update.unknown')}</dd>
          </>
        )}
      </dl>
      {!st.check_enabled && <p className="muted">{t('update.checkOff')}</p>}
      {st.error && <p className="error">{t('update.checkFailed', { error: st.error })}</p>}
      {st.check_enabled && !st.error && !st.update_available && st.latest && <p className="ok">{t('update.upToDate')}</p>}
      {st.update_available && st.latest && (
        <>
          <p>
            {t('update.available', { version: st.latest.version })}{' '}
            <a href={st.latest.url} target="_blank" rel="noreferrer">
              {t('update.notes')}
            </a>
          </p>
          {st.mode !== 'manual' ? (
            <p>
              <button
                className="button"
                disabled={applying}
                onClick={async () => {
                  if (!confirm(t('update.confirm'))) return
                  setError('')
                  try {
                    await api.updateApply()
                    setApplying(true)
                  } catch (e) {
                    setError(e instanceof Error ? e.message : String(e))
                  }
                }}
              >
                {applying ? t('update.applying') : t('update.apply')}
              </button>
            </p>
          ) : (
            <>
              <p className="muted">{t(st.docker ? 'update.manualDocker' : 'update.manualHost')}</p>
              <pre>{cmd}</pre>
            </>
          )}
        </>
      )}
      {error && <p className="error">{error}</p>}
      {st.check_enabled && (
        <p>
          <button
            className="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true)
              await load(true)
              setBusy(false)
            }}
          >
            {t('update.check')}
          </button>{' '}
          {st.checked_at && <span className="muted">{t('update.checkedAt', { time: formatTime(st.checked_at, locale) })}</span>}
        </p>
      )}
      {st.auto_last && <p className="muted">{t('update.autoLast', { time: formatTime(st.auto_last.at, locale), message: st.auto_last.message })}</p>}
      <p className="muted">{st.mode !== 'manual' ? t('update.updaterNote') : t('update.noUpdaterNote')}</p>
    </section>
  )
}

function SlotEditor({ slot, onChange, label, note }: { slot: ScheduleSlot; onChange: (s: ScheduleSlot) => void; label: string; note?: string }) {
  const { t } = useI18n()
  const days = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] as const
  const hh = String(Math.floor(slot.minute / 60)).padStart(2, '0')
  const mm = String(slot.minute % 60).padStart(2, '0')
  return (
    <div className="schedule-row">
      <label>
        <input type="checkbox" checked={slot.enabled} onChange={(e) => onChange({ ...slot, enabled: e.target.checked })} /> {label}
      </label>
      {slot.enabled && (
        <p>
          <select value={slot.every} aria-label={t('schedule.every')} onChange={(e) => onChange({ ...slot, every: e.target.value as ScheduleSlot['every'] })}>
            <option value="daily">{t('schedule.daily')}</option>
            <option value="weekly">{t('schedule.weekly')}</option>
          </select>{' '}
          {slot.every === 'weekly' && (
            <select value={slot.weekday} aria-label={t('schedule.weekday')} onChange={(e) => onChange({ ...slot, weekday: Number(e.target.value) })}>
              {days.map((d, i) => (
                <option key={d} value={i}>
                  {t(`schedule.${d}`)}
                </option>
              ))}
            </select>
          )}{' '}
          <input
            type="time"
            value={`${hh}:${mm}`}
            aria-label={t('schedule.time')}
            onChange={(e) => {
              const [h, m] = e.target.value.split(':').map(Number)
              if (Number.isFinite(h) && Number.isFinite(m)) onChange({ ...slot, minute: h * 60 + m })
            }}
          />
        </p>
      )}
      {note && <p className="muted">{note}</p>}
    </div>
  )
}

function ScheduleCard() {
  const { t } = useI18n()
  const [sched, setSched] = useState<Schedules | null>(null)
  const [update, setUpdate] = useState<UpdateStatus | null>(null)
  const [error, setError] = useState('')
  const [saved, setSaved] = useState(false)
  useEffect(() => {
    api.schedule().then(setSched).catch(() => setSched(null))
    api.update().then(setUpdate).catch(() => setUpdate(null))
  }, [])
  if (!sched) return null
  const canAuto = update ? update.mode !== 'manual' && update.check_enabled : false
  return (
    <section className="card">
      <h3>{t('schedule.title')}</h3>
      <p className="muted">{t('schedule.desc')}</p>
      <SlotEditor
        label={t('schedule.backup')}
        slot={sched.backup}
        onChange={(backup) => (setSaved(false), setSched({ ...sched, backup }))}
      />
      <SlotEditor
        label={t('schedule.update')}
        slot={sched.update}
        onChange={(u) => (setSaved(false), setSched({ ...sched, update: u }))}
        note={canAuto ? t('schedule.updateNote') : t('schedule.updateNoUpdater')}
      />
      {error && <p className="error">{error}</p>}
      <p>
        <button
          className="button"
          onClick={async () => {
            setError('')
            try {
              // Ortszeit des Browsers festhalten; der Server rechnet damit in UTC um.
              setSched(await api.saveSchedule({ ...sched, utc_offset_min: -new Date().getTimezoneOffset() }))
              setSaved(true)
            } catch (e) {
              setError(e instanceof Error ? e.message : String(e))
            }
          }}
        >
          {t('schedule.save')}
        </button>{' '}
        {saved && <span className="ok">{t('schedule.saved')}</span>}
      </p>
      <p className="muted">{t('schedule.tzNote')}</p>
    </section>
  )
}

function BackupCard() {
  const { t, locale } = useI18n()
  const [st, setSt] = useState<BackupStatus | null>(null)
  const [pw, setPw] = useState('')
  const [error, setError] = useState('')
  const [notice] = useState(() => new URLSearchParams(location.search).get('backup'))
  const load = () => api.backup().then(setSt).catch(() => setSt(null))
  useEffect(() => {
    void load()
  }, [])
  // Läuft ein Backup, alle paar Sekunden nachfragen (nur dann).
  useEffect(() => {
    if (!st?.running) return
    const id = setInterval(() => void load(), 3000)
    return () => clearInterval(id)
  }, [st?.running])
  if (!st) return null
  const missing = [!st.restic && 'restic', !st.rclone && 'rclone'].filter(Boolean).join(', ')
  const guard = async (fn: () => Promise<unknown>) => {
    setError('')
    try {
      await fn()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
    await load()
  }
  const ready = st.drive_connected && st.password_set && !missing
  return (
    <section className="card">
      <h3>{t('backup.title')}</h3>
      <p className="muted">{t('backup.desc')}</p>
      {notice === 'ok' && <p>{t('backup.consentOk')}</p>}
      {notice === 'error' && <p className="error">{t('backup.consentError')}</p>}
      {missing && <p className="error">{t('backup.tools', { tools: missing })}</p>}
      {!st.drive_available && <p className="error">{t('backup.noGoogle')}</p>}
      <h4>{t('backup.step1')}</h4>
      <p>
        {st.drive_connected ? `${t('backup.connected')}${st.drive_account ? `: ${st.drive_account}` : ''}` : t('backup.notConnected')}{' '}
        {st.drive_available && (
          <a className="button small" href="/oauth/google/backup">
            {st.drive_connected ? t('backup.switch') : t('backup.connect')}
          </a>
        )}{' '}
        {st.drive_connected && (
          <button
            className="button small danger"
            onClick={() => confirm(t('backup.disconnectConfirm')) && guard(() => api.backupDisconnect())}
          >
            {t('backup.disconnect')}
          </button>
        )}
      </p>
      <p className="muted">{t('backup.testingNote')}</p>
      <h4>{t('backup.step2')}</h4>
      {st.password_set ? (
        <p>{t('backup.passwordSet')}</p>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void guard(async () => {
              await api.backupPassword(pw)
              setPw('')
            })
          }}
        >
          <p className="muted">{t('backup.passwordHelp')}</p>
          <input
            type="password"
            value={pw}
            onChange={(e) => setPw(e.target.value)}
            placeholder={t('backup.passwordPlaceholder')}
            aria-label={t('backup.passwordPlaceholder')}
            autoComplete="new-password"
            minLength={12}
            required
          />{' '}
          <button className="button" type="submit">
            {t('backup.passwordSave')}
          </button>
        </form>
      )}
      {error && <p className="error">{error}</p>}
      {st.last?.reconnect && <p className="error">{t('backup.reconnect')}</p>}
      <p>
        <button className="button" disabled={!ready || st.running} onClick={() => guard(() => api.backupRun())}>
          {st.running ? t('backup.running') : t('backup.run')}
        </button>
      </p>
      {st.last ? (
        <>
          <p className={st.last.ok ? 'muted' : 'error'}>{t('backup.last', { time: formatTime(st.last.at, locale) })}</p>
          {st.last.last_ok_at && <p className="muted">{t('backup.lastOk', { time: formatTime(st.last.last_ok_at, locale) })}</p>}
          {!st.last.ok && <pre className="muted">{st.last.message}</pre>}
        </>
      ) : (
        <p className="muted">{t('backup.never')}</p>
      )}
      {ready && <p className="muted">{t('backup.autoNote')}</p>}
    </section>
  )
}

function Status() {
  const { t } = useI18n()
  const [h, setH] = useState<Health | null>(null)
  useEffect(() => {
    api.health().then(setH).catch(() => setH(null))
  }, [])
  if (!h) return null
  const model = {
    disabled: t('settings.embedDisabled'),
    unloaded: t('settings.embedUnloaded'),
    loaded: t('settings.embedLoaded'),
    failed: t('settings.embedFailed'),
  }[h.embed_model]
  const [done, total] = h.embedded_chunks ?? [0, 0]
  return (
    <section className="card">
      <h3>{t('settings.serverTitle')}</h3>
      <dl className="facts">
        <dt>{t('settings.status')}</dt>
        <dd className={h.status === 'ok' ? 'ok' : 'warn'}>{h.status === 'ok' ? t('common.ok') : t('common.degraded')}</dd>
        <dt>{t('settings.version')}</dt>
        <dd>{h.version}</dd>
        <dt>{t('settings.uptime')}</dt>
        <dd>{duration(h.uptime_secs)}</dd>
        {h.rss_bytes != null && (
          <>
            <dt>{t('settings.ram')}</dt>
            <dd>{(h.rss_bytes / 1048576).toFixed(1)} MB</dd>
          </>
        )}
        <dt>{t('settings.embedModel')}</dt>
        <dd>{model}</dd>
        {h.embed_model !== 'disabled' && (
          <>
            <dt>{t('settings.vectors')}</dt>
            <dd>{t('settings.vectorsVal', { done, total })}</dd>
          </>
        )}
      </dl>
    </section>
  )
}

function duration(secs: number) {
  const d = Math.floor(secs / 86400)
  const h = Math.floor((secs % 86400) / 3600)
  const m = Math.floor((secs % 3600) / 60)
  return d ? `${d} d ${h} h` : h ? `${h} h ${m} min` : `${m} min`
}

function Clients() {
  const { locale, t } = useI18n()
  const [clients, setClients] = useState<Client[] | null>(null)
  const load = () => {
    api.clients().then(setClients)
  }
  useEffect(load, [])
  const revoke = async (c: Client) => {
    if (!confirm(t('settings.revokeConfirm', { name: c.name }))) return
    await api.revokeClient(c.id)
    load()
  }
  return (
    <section className="card">
      <h3>{t('settings.clientsTitle')}</h3>
      <p className="muted">
        {t('settings.clientsHelp1')} <code>/mcp</code>{t('settings.clientsHelp2')}{' '}
        <code>blossomd token create</code> {t('settings.clientsHelp3')}
      </p>
      {clients && clients.length === 0 && <p className="muted">{t('common.noneDot')}</p>}
      {clients && clients.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>{t('settings.colName')}</th>
              <th>{t('settings.colKind')}</th>
              <th>{t('settings.colScopes')}</th>
              <th>{t('settings.colLastSeen')}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {clients.map((c) => (
              <tr key={c.id}>
                <td>{c.name}</td>
                <td>{c.kind}</td>
                <td className="scopes">{c.scopes.join(' ')}</td>
                <td>{c.last_seen ? formatTime(c.last_seen, locale) : t('common.never')}</td>
                <td>
                  <button className="button small danger" onClick={() => revoke(c)}>
                    {t('settings.revoke')}
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  )
}

function Suggestions() {
  const { t } = useI18n()
  const [items, setItems] = useState<MergeSuggestion[] | null>(null)
  const load = () => {
    api.suggestions().then(setItems).catch(() => setItems([]))
  }
  useEffect(load, [])
  const merge = async (from: MergeSuggestion['a'], into: MergeSuggestion['a']) => {
    if (!confirm(t('settings.mergeAliasConfirm', { from: from.name, into: into.name }))) return
    await api.mergeEntity(from.id, into.id)
    load()
  }
  if (!items || items.length === 0) return null
  return (
    <section className="card">
      <h3>{t('settings.suggestionsDupTitle')}</h3>
      <ul className="plain suggestions">
        {items.map((s) => (
          <li key={`${s.a.id}-${s.b.id}`}>
            <a {...linkProps({ page: 'entity', id: s.a.id })}>{s.a.name}</a>
            {' ≈ '}
            <a {...linkProps({ page: 'entity', id: s.b.id })}>{s.b.name}</a>
            <small className="muted">
              {' '}
              {Math.round(s.score * 100)} % ({s.reason === 'name' ? t('settings.reasonSpelling') : t('settings.reasonMeaning')})
            </small>
            <span className="actions">
              <button className="button small" onClick={() => merge(s.b, s.a)}>
                → {s.a.name}
              </button>
              <button className="button small" onClick={() => merge(s.a, s.b)}>
                → {s.b.name}
              </button>
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}

function Audit() {
  const { locale, t } = useI18n()
  const [entries, setEntries] = useState<AuditEntry[]>([])
  const [done, setDone] = useState(false)
  const [clients, setClients] = useState<Client[]>([])
  const names = useMemo(() => new Map(clients.map((c) => [c.id, c.name])), [clients])
  const more = async (before: number) => {
    const page = await api.audit(before, 50)
    setEntries((cur) => [...cur, ...page])
    setDone(page.length < 50)
  }
  useEffect(() => {
    api.audit(undefined, 50).then((page) => {
      setEntries(page)
      setDone(page.length < 50)
    })
    api.clients().then(setClients).catch(() => undefined)
  }, [])
  return (
    <section className="card">
      <h3>{t('settings.auditLogTitle')}</h3>
      <table>
        <thead>
          <tr>
            <th>{t('settings.auditColTime')}</th>
            <th>{t('settings.auditColClient')}</th>
            <th>{t('settings.colAction')}</th>
            <th>{t('settings.colTarget')}</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((e) => (
            <tr key={e.seq}>
              <td>{formatTime(e.ts, locale)}</td>
              <td>{e.client_id ? (names.get(e.client_id) ?? '?') : t('knowledge.web')}</td>
              <td>{e.action}</td>
              <td className="target">{e.target}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {!done && entries.length > 0 && (
        <button className="button" onClick={() => more(entries[entries.length - 1].seq)}>
          {t('settings.auditLoadOlder')}
        </button>
      )}
    </section>
  )
}
