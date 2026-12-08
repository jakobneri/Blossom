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
import { linkProps } from '../router.ts'

const KIND_LABELS: Record<KnowledgeKind, string> = {
  fact: 'Fakt',
  preference: 'Vorliebe',
  reference: 'Referenz',
  summary: 'Zusammenfassung',
}

function kindLabel(k: KnowledgeKind): string {
  return KIND_LABELS[k] ?? k
}

function clientLabel(createdBy: Id | null | undefined, clientNames: ReadonlyMap<Id, string>): string {
  if (!createdBy) return 'Web'
  return clientNames.get(createdBy) ?? 'Unbekannter Client'
}

function isFirstOlder(a: Knowledge, b: Knowledge): boolean {
  if (a.created_at !== b.created_at) return a.created_at < b.created_at
  return a.id <= b.id
}

function sectionCount(shown: number, remainingTotal: number): string {
  return remainingTotal > shown ? `${shown} von ${remainingTotal}` : String(remainingTotal)
}

export default function MaintenanceView({
  onReport,
  onDismissChanged,
}: {
  onReport?: (report: MaintenanceReport) => void
  onDismissChanged?: () => void
}) {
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
        setActionError('Konflikt: Ein Eintrag wurde inzwischen geändert. Der Bericht wurde neu geladen.')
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
          <h2>Pflege</h2>
          <p className="muted">Dubletten, Konflikte, kürzlich abgelaufenes Wissen und verwaiste Entitäten prüfen.</p>
        </div>
        <button
          type="button"
          className="button"
          onClick={() => {
            setActionError('')
            setReloadSeq((s) => s + 1)
          }}
          disabled={loading}
        >
          {loading ? 'Lädt …' : 'Aktualisieren'}
        </button>
      </header>

      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}

      {!report && loading && <p className="muted">Lädt …</p>}

      {report && (
        <div className="maint-sections">
          <details className="maint-section" open>
            <summary className="maint-section-head">
              <span>Mögliche Duplikate</span>
              <span className="maint-count">{sectionCount(visibleDups.length, dupsRemainingTotal)}</span>
            </summary>
            <div className="maint-section-body">
              {visibleDups.length === 0 ? (
                <p className="muted">Keine möglichen Duplikate.</p>
              ) : (
                <ul className="maint-list">
                  {visibleDups.map((pair) => {
                    const key = canonicalPairKey(pair.a.id, pair.b.id)
                    const busy = busyKey === `dup:${key}`
                    return (
                      <li key={key} className="maint-card">
                        <div className="maint-card-meta">
                          <span className="tag">{Math.round(pair.similarity * 100)} % Ähnlichkeit</span>
                        </div>
                        <div className="maint-pair-grid">
                          <PairSide k={pair.a} label="Links" clientNames={clientNames} />
                          <PairSide k={pair.b} label="Rechts" clientNames={clientNames} />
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
                            Behalten: links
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
                            Behalten: rechts
                          </button>
                          <button
                            type="button"
                            className="button small ghost"
                            disabled={busyKey !== null}
                            onClick={() => ignoreDuplicate(pair.a.id, pair.b.id)}
                          >
                            Kein Duplikat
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
              <span>Mögliche Konflikte</span>
              <span className="maint-count">
                {sectionCount(visibleConflicts.length, conflictsRemainingTotal)}
              </span>
            </summary>
            <div className="maint-section-body">
              {visibleConflicts.length === 0 ? (
                <p className="muted">Keine möglichen Konflikte.</p>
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
                          <span className="tag">{Math.round(pair.similarity * 100)} % Ähnlichkeit</span>
                          {pair.shared_entities.map((ent) => (
                            <span key={ent} className="tag">
                              {ent}
                            </span>
                          ))}
                        </div>
                        <div className="maint-pair-grid">
                          <PairSide
                            k={pair.a}
                            label={aOlder ? 'Älter' : 'Neuer'}
                            clientNames={clientNames}
                          />
                          <PairSide
                            k={pair.b}
                            label={aOlder ? 'Neuer' : 'Älter'}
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
                            Neuerer ersetzt älteren
                          </button>
                          <button
                            type="button"
                            className="button small ghost"
                            disabled={busyKey !== null}
                            onClick={() => ignoreConflict(pair.a.id, pair.b.id)}
                          >
                            Beide gelten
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
              <span>Abgelaufen</span>
              <span className="maint-count">
                {sectionCount(report.expired.items.length, report.expired.total)}
              </span>
            </summary>
            <div className="maint-section-body">
              {report.expired.items.length === 0 ? (
                <p className="muted">Keine abgelaufenen Einträge in den letzten 90 Tagen.</p>
              ) : (
                <ul className="maint-list">
                  {report.expired.items.map((k) => {
                    const busy = busyKey === `exp:${k.id}`
                    return (
                      <li key={k.id} className="maint-card">
                        <div className="k-meta">
                          <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind)}</span>
                          {k.scope && <span className="tag">{k.scope}</span>}
                          <small className="muted">
                            {clientLabel(k.created_by, clientNames)} · abgelaufen am{' '}
                            {formatTime(k.valid_to)} · v{k.version}
                          </small>
                        </div>
                        <p className="k-content maint-expired-text">{k.content}</p>
                        {k.superseded_by && (
                          <small className="k-supersede">
                            ersetzt durch{' '}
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
                            Wieder gültig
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
              <span>Verwaiste Entitäten</span>
              <span className="maint-count">
                {sectionCount(report.orphan_entities.items.length, report.orphan_entities.total)}
              </span>
            </summary>
            <div className="maint-section-body">
              {report.orphan_entities.items.length === 0 ? (
                <p className="muted">Keine verwaisten Entitäten.</p>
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
                <span>Merge-Vorschläge</span>
                <span className="maint-count">
                  {sectionCount(
                    report.merge_suggestions.items.length,
                    report.merge_suggestions.total,
                  )}
                </span>
              </summary>
              <div className="maint-section-body">
                {report.merge_suggestions.items.length === 0 ? (
                  <p className="muted">Keine Merge-Vorschläge.</p>
                ) : (
                  <ul className="plain maint-entity-list">
                    {report.merge_suggestions.items.map((s) => (
                      <li key={`${s.a.id}-${s.b.id}`} className="maint-entity-row">
                        <a {...linkProps({ page: 'entity', id: s.a.id })}>{s.a.name}</a>
                        <span className="muted">≈</span>
                        <a {...linkProps({ page: 'entity', id: s.b.id })}>{s.b.name}</a>
                        <small className="muted">
                          {Math.round(s.score * 100)} % (
                          {s.reason === 'name' ? 'Schreibweise' : 'Bedeutung'})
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
  return (
    <div className="maint-pair-side">
      <div className="k-meta">
        <span className="tag">{label}</span>
        <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind)}</span>
        {k.scope && <span className="tag">{k.scope}</span>}
        <small className="muted">
          {clientLabel(k.created_by, clientNames)} · {formatTime(k.created_at)} · v{k.version}
        </small>
      </div>
      <p className="k-content">{k.content}</p>
    </div>
  )
}
