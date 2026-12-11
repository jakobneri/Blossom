import { useEffect, useMemo, useState } from 'react'
import { api, formatTime, type AuditEntry, type Client, type Health, type MergeSuggestion } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps } from '../router.ts'
import { LogoutIcon } from '../components/Icons.tsx'
import AppearanceSettings from './AppearanceSettings.tsx'
import ImportSettings from './ImportSettings.tsx'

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
      <AppearanceSettings />
      <Status />
      <Clients />
      <Suggestions />
      <Audit />
      <ImportSettings />
      <section className="card">
        <h3>{t('settings.importExportTitle')}</h3>
        <p className="muted">{t('settings.importExportDesc')}</p>
      </section>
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
