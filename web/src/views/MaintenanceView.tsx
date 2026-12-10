import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  ApiError,
  api,
  formatTime,
  type Client,
  type Id,
  type Knowledge,
  type KnowledgeKind,
  type MaintenanceReport,
} from '../api.ts'
import {
  DISMISSED_CONFLICTS_KEY,
  DISMISSED_DUPLICATES_KEY,
  canonicalPairKey,
  dismissPair,
  loadDismissedPairs,
} from '../maintenanceStorage.ts'
import { translate, useI18n, type Locale, type TranslationKey } from '../i18n.tsx'
import { RefreshIcon } from '../components/Icons.tsx'
import { linkProps } from '../router.ts'

const KIND_KEYS: Record<KnowledgeKind, TranslationKey> = {
  fact: 'knowledge.fact',
  preference: 'knowledge.preference',
  reference: 'knowledge.reference',
  summary: 'knowledge.summary',
}

function kindLabel(k: KnowledgeKind, locale: Locale): string {
  const key = KIND_KEYS[k]
  return key ? translate(locale, key) : k
}

function clientLabel(createdBy: Id | null | undefined, clientNames: ReadonlyMap<Id, string>, locale: Locale): string {
  if (!createdBy) return translate(locale, 'knowledge.web')
  return clientNames.get(createdBy) ?? translate(locale, 'knowledge.unknownClient')
}

function isFirstOlder(a: Knowledge, b: Knowledge): boolean {
  if (a.created_at !== b.created_at) return a.created_at < b.created_at
  return a.id <= b.id
}

function sectionCount(shown: number, remainingTotal: number, locale: Locale): string {
  return remainingTotal > shown ? translate(locale, 'maint.countOf', { shown, total: remainingTotal }) : String(remainingTotal)
}

export default function MaintenanceView({
  onReport,
  onDismissChanged,
}: {
  onReport?: (report: MaintenanceReport) => void
  onDismissChanged?: () => void
}) {
  const { locale, t } = useI18n()
  const [reloadSeq, setReloadSeq] = useState(0)
  const [fetched, setFetched] = useState<{
    seq: number
    report?: MaintenanceReport
    error?: string
  } | null>(null)
  const [clients, setClients] = useState<Client[]>([])
  const [actionError, setActionError] = useState('')
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [dismissedDups, setDismissedDups] = useState<Set<string>>(() =>
    loadDismissedPairs(DISMISSED_DUPLICATES_KEY),
  )
  const [dismissedConflicts, setDismissedConflicts] = useState<Set<string>>(() =>
    loadDismissedPairs(DISMISSED_CONFLICTS_KEY),
  )

  const refreshReport = useCallback(async () => {
    const data = await api.maintenance()
    setFetched((prev) => ({ seq: prev?.seq ?? 0, report: data }))
    onReport?.(data)
  }, [onReport])

  useEffect(() => {
    let stale = false
    api
      .maintenance()
      .then((data) => {
        if (stale) return
        setFetched({ seq: reloadSeq, report: data })
        onReport?.(data)
      })
      .catch((e: Error) => {
        if (!stale) setFetched({ seq: reloadSeq, error: e.message })
      })
    return () => {
      stale = true
    }
  }, [reloadSeq, onReport])

  useEffect(() => {
    api.clients().then(setClients).catch(() => setClients([]))
  }, [])

  const report = fetched?.report ?? null
  const loading = fetched === null || fetched.seq !== reloadSeq
  const error = actionError || (fetched?.seq === reloadSeq ? fetched.error ?? '' : '')

  const clientNames = useMemo(() => new Map(clients.map((c) => [c.id, c.name])), [clients])

  const runAction = async (key: string, action: () => Promise<unknown>) => {
    if (busyKey) return
    setBusyKey(key)
    setActionError('')
    try {
      await action()
      await refreshReport()
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        await refreshReport().catch(() => undefined)
        setActionError(t('maint.conflictReload'))
      } else {
        setActionError((e as Error).message)
      }
    } finally {
      setBusyKey(null)
    }
  }

  const visibleDups = useMemo(() => {
    if (!report) return []
    return report.possible_duplicates.items.filter(
      (p) => !dismissedDups.has(canonicalPairKey(p.a.id, p.b.id)),
    )
  }, [report, dismissedDups])

  const dupsRemainingTotal = useMemo(() => {
    if (!report) return 0
    const hidden = report.possible_duplicates.items.length - visibleDups.length
    return Math.max(0, report.possible_duplicates.total - hidden)
  }, [report, visibleDups])

  const visibleConflicts = useMemo(() => {
    if (!report) return []
    return report.possible_conflicts.items.filter(
      (p) => !dismissedConflicts.has(canonicalPairKey(p.a.id, p.b.id)),
    )
  }, [report, dismissedConflicts])

  const conflictsRemainingTotal = useMemo(() => {
    if (!report) return 0
    const hidden = report.possible_conflicts.items.length - visibleConflicts.length
    return Math.max(0, report.possible_conflicts.total - hidden)
  }, [report, visibleConflicts])

  const ignoreDuplicate = (a: Id, b: Id) => {
    setDismissedDups(dismissPair(DISMISSED_DUPLICATES_KEY, a, b))
    onDismissChanged?.()
  }

  const ignoreConflict = (a: Id, b: Id) => {
    setDismissedConflicts(dismissPair(DISMISSED_CONFLICTS_KEY, a, b))
    onDismissChanged?.()
  }

  return (
    <section className="page maintenance">
      <header className="page-head">
        <div>
          <h2>{t('maint.title')}</h2>
          <p className="muted">{t('maint.subtitleLong')}</p>
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={() => {
            setActionError('')
            setReloadSeq((s) => s + 1)
          }}
          disabled={loading}
          aria-label={t('maint.refresh')}
          data-tip={t('maint.refresh')}
          data-tip-pos="bottom-end"
        >
          <RefreshIcon size={15} className={loading ? 'spin' : undefined} />
        </button>
      </header>

      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}

      {!report && loading && <p className="muted">{t('common.loading')}</p>}

      {report && (
        <div className="maint-sections">
          <details className="maint-section" open>
            <summary className="maint-section-head">
              <span>{t('maint.dupsHeading')}</span>
              <span className="maint-count">{sectionCount(visibleDups.length, dupsRemainingTotal, locale)}</span>
            </summary>
            <div className="maint-section-body">
              {visibleDups.length === 0 ? (
                <p className="muted">{t('maint.noDups')}</p>
              ) : (
                <ul className="maint-list">
                  {visibleDups.map((pair) => {
                    const key = canonicalPairKey(pair.a.id, pair.b.id)
                    const busy = busyKey === `dup:${key}`
                    return (
                      <li key={key} className="maint-card">
                        <div className="maint-card-meta">
                          <span className="tag">{t('maint.similarityTag', { pct: Math.round(pair.similarity * 100) })}</span>
                        </div>
                        <div className="maint-pair-grid">
                          <PairSide k={pair.a} label={t('maint.left')} clientNames={clientNames} />
                          <PairSide k={pair.b} label={t('maint.right')} clientNames={clientNames} />
                        </div>
                        <div className="actions">
                          <button
                            type="button"
                            className="button small primary"
                            disabled={busy || busyKey !== null}
                            onClick={() =>
                              void runAction(`dup:${key}`, () =>
                                api.deleteKnowledge(pair.b.id, pair.b.version),
                              )
                            }
                          >
                            {t('maint.keepLeft')}
                          </button>
                          <button
                            type="button"
                            className="button small primary"
                            disabled={busy || busyKey !== null}
                            onClick={() =>
                              void runAction(`dup:${key}`, () =>
                                api.deleteKnowledge(pair.a.id, pair.a.version),
                              )
                            }
                          >
                            {t('maint.keepRight')}
                          </button>
                          <button
                            type="button"
                            className="button small ghost"
                            disabled={busyKey !== null}
                            onClick={() => ignoreDuplicate(pair.a.id, pair.b.id)}
                          >
                            {t('maint.notDuplicate')}
                          </button>
                        </div>
                      </li>
                    )
                  })}
                </ul>
              )}
            </div>
          </details>

          <details className="maint-section" open>
            <summary className="maint-section-head">
              <span>{t('maint.conflictsHeading')}</span>
              <span className="maint-count">
                {sectionCount(visibleConflicts.length, conflictsRemainingTotal, locale)}
              </span>
            </summary>
            <div className="maint-section-body">
              {visibleConflicts.length === 0 ? (
                <p className="muted">{t('maint.noConflicts')}</p>
              ) : (
                <ul className="maint-list">
                  {visibleConflicts.map((pair) => {
                    const key = canonicalPairKey(pair.a.id, pair.b.id)
                    const busy = busyKey === `conf:${key}`
                    const aOlder = isFirstOlder(pair.a, pair.b)
                    const older = aOlder ? pair.a : pair.b
                    return (
                      <li key={key} className="maint-card">
                        <div className="maint-card-meta">
                          <span className="tag">{t('maint.similarityTag', { pct: Math.round(pair.similarity * 100) })}</span>
                          {pair.shared_entities.map((ent) => (
                            <span key={ent} className="tag">
                              {ent}
                            </span>
                          ))}
                        </div>
                        <div className="maint-pair-grid">
                          <PairSide
                            k={pair.a}
                            label={aOlder ? t('maint.older') : t('maint.newer')}
                            clientNames={clientNames}
                          />
                          <PairSide
                            k={pair.b}
                            label={aOlder ? t('maint.newer') : t('maint.older')}
                            clientNames={clientNames}
                          />
                        </div>
                        <div className="actions">
                          <button
                            type="button"
                            className="button small primary"
                            disabled={busy || busyKey !== null}
                            onClick={() =>
                              void runAction(`conf:${key}`, () =>
                                api.updateKnowledge(older.id, {
                                  valid_to: Date.now(),
                                  version: older.version,
                                }),
                              )
                            }
                          >
                            {t('maint.newerReplacesOlder')}
                          </button>
                          <button
                            type="button"
                            className="button small ghost"
                            disabled={busyKey !== null}
                            onClick={() => ignoreConflict(pair.a.id, pair.b.id)}
                          >
                            {t('maint.bothValid')}
                          </button>
                        </div>
                      </li>
                    )
                  })}
                </ul>
              )}
            </div>
          </details>

          <details className="maint-section" open>
            <summary className="maint-section-head">
              <span>{t('maint.expiredHeading')}</span>
              <span className="maint-count">
                {sectionCount(report.expired.items.length, report.expired.total, locale)}
              </span>
            </summary>
            <div className="maint-section-body">
              {report.expired.items.length === 0 ? (
                <p className="muted">{t('maint.noExpired')}</p>
              ) : (
                <ul className="maint-list">
                  {report.expired.items.map((k) => {
                    const busy = busyKey === `exp:${k.id}`
                    return (
                      <li key={k.id} className="maint-card">
                        <div className="k-meta">
                          <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind, locale)}</span>
                          {k.scope && <span className="tag">{k.scope}</span>}
                          <small className="muted">
                            {clientLabel(k.created_by, clientNames, locale)} ·{' '}
                            {t('maint.expiredOn', { time: formatTime(k.valid_to, locale) })} · v{k.version}
                          </small>
                        </div>
                        <p className="k-content maint-expired-text">{k.content}</p>
                        {k.superseded_by && (
                          <small className="k-supersede">
                            {t('entity.supersededBy')}{' '}
                            <a {...linkProps({ page: 'knowledge', focus: k.superseded_by.id })}>
                              {k.superseded_by.preview}
                            </a>
                          </small>
                        )}
                        <div className="actions">
                          <button
                            type="button"
                            className="button small"
                            disabled={busy || busyKey !== null}
                            onClick={() =>
                              void runAction(`exp:${k.id}`, () =>
                                api.updateKnowledge(k.id, { valid_to: null, version: k.version }),
                              )
                            }
                          >
                            {t('maint.makeValid')}
                          </button>
                        </div>
                      </li>
                    )
                  })}
                </ul>
              )}
            </div>
          </details>

          <details className="maint-section" open>
            <summary className="maint-section-head">
              <span>{t('maint.orphansHeading')}</span>
              <span className="maint-count">
                {sectionCount(report.orphan_entities.items.length, report.orphan_entities.total, locale)}
              </span>
            </summary>
            <div className="maint-section-body">
              {report.orphan_entities.items.length === 0 ? (
                <p className="muted">{t('maint.noOrphans')}</p>
              ) : (
                <ul className="plain maint-entity-list">
                  {report.orphan_entities.items.map((e) => (
                    <li key={e.id} className="maint-entity-row">
                      <span className="kind kind-entity">{e.type}</span>
                      <a {...linkProps({ page: 'entity', id: e.id })}>{e.name}</a>
                      {e.aliases.length > 0 && (
                        <small className="muted">({e.aliases.join(', ')})</small>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </details>

          {report.merge_suggestions && (
            <details className="maint-section" open>
              <summary className="maint-section-head">
                <span>{t('maint.mergesHeading')}</span>
                <span className="maint-count">
                  {sectionCount(
                    report.merge_suggestions.items.length,
                    report.merge_suggestions.total,
                    locale,
                  )}
                </span>
              </summary>
              <div className="maint-section-body">
                {report.merge_suggestions.items.length === 0 ? (
                  <p className="muted">{t('maint.noMerges')}</p>
                ) : (
                  <ul className="plain maint-entity-list">
                    {report.merge_suggestions.items.map((s) => (
                      <li key={`${s.a.id}-${s.b.id}`} className="maint-entity-row">
                        <a {...linkProps({ page: 'entity', id: s.a.id })}>{s.a.name}</a>
                        <span className="muted">≈</span>
                        <a {...linkProps({ page: 'entity', id: s.b.id })}>{s.b.name}</a>
                        <small className="muted">
                          {Math.round(s.score * 100)} % (
                          {s.reason === 'name' ? t('settings.reasonSpelling') : t('settings.reasonMeaning')})
                        </small>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </details>
          )}
        </div>
      )}
    </section>
  )
}

function PairSide({
  k,
  label,
  clientNames,
}: {
  k: Knowledge
  label: string
  clientNames: ReadonlyMap<Id, string>
}) {
  const { locale } = useI18n()
  return (
    <div className="maint-pair-side">
      <div className="k-meta">
        <span className="tag">{label}</span>
        <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind, locale)}</span>
        {k.scope && <span className="tag">{k.scope}</span>}
        <small className="muted">
          {clientLabel(k.created_by, clientNames, locale)} · {formatTime(k.created_at, locale)} · v{k.version}
        </small>
      </div>
      <p className="k-content">{k.content}</p>
    </div>
  )
}
