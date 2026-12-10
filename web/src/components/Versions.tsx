import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { ApiError, formatTime, type Id, type Revision } from '../api.ts'
import { diffLines, diffMeta, groupDiffBlocks, type DiffLine, type DiffSource } from '../diff.ts'
import { useI18n } from '../i18n.tsx'

export interface VersionsProps<T> {
  id: Id
  currentVersion: number
  loadRevisions: (id: Id) => Promise<Revision<T>[]>
  restoreRevision: (id: Id, rev: number, version: number) => Promise<T>
  onRestored: (restored: T) => void
  onConflict?: () => void
  renderPreview: (rev: Revision<T>) => ReactNode
  getDiffSource?: (rev: Revision<T>) => DiffSource
  clientNames?: ReadonlyMap<Id, string>
  initialError?: string
}

function DiffLineRow({ line }: { line: DiffLine }) {
  const sigil = line.kind === 'add' ? '+' : line.kind === 'remove' ? '−' : ' '
  return (
    <div className={`diff-line diff-line-${line.kind}`}>
      <span className="diff-sigil" aria-hidden={line.kind === 'equal' ? true : undefined}>
        {sigil}
      </span>
      <span className="diff-text">{line.text.length > 0 ? line.text : '\u00a0'}</span>
    </div>
  )
}

/** Gemeinsame Versionsliste für Notizen und Agent-Wissen (Ausklappen, Diff/Volltext, Wiederherstellen). */
export default function Versions<T>({
  id,
  currentVersion,
  loadRevisions,
  restoreRevision,
  onRestored,
  onConflict,
  renderPreview,
  getDiffSource,
  clientNames,
  initialError,
}: VersionsProps<T>) {
  const { locale, t } = useI18n()
  const [revs, setRevs] = useState<Revision<T>[] | null>(null)
  const [open, setOpen] = useState<number | null>(null)
  const [viewMode, setViewMode] = useState<'diff' | 'full'>('diff')
  const [expandedBlocks, setExpandedBlocks] = useState<ReadonlySet<number>>(() => new Set())
  const [error, setError] = useState(initialError ?? '')
  const [restoringRev, setRestoringRev] = useState<number | null>(null)
  const [reload, setReload] = useState(0)

  useEffect(() => {
    let stale = false
    loadRevisions(id)
      .then((r) => {
        if (!stale) setRevs([...r].sort((a, b) => b.version - a.version))
      })
      .catch((e: Error) => {
        if (!stale) setError(e.message)
      })
    return () => {
      stale = true
    }
  }, [id, currentVersion, reload, loadRevisions])

  const openDiff = useMemo(() => {
    if (!revs || open === null || !getDiffSource) return null
    const idx = revs.findIndex((r) => r.version === open)
    if (idx === -1) return null
    const cur = revs[idx]
    const prev = idx + 1 < revs.length ? revs[idx + 1] : undefined
    const nextSrc = getDiffSource(cur)
    const prevSrc = prev ? getDiffSource(prev) : { text: '', meta: [] }
    const metaLines = diffMeta(prevSrc.meta, nextSrc.meta)
    const blocks = groupDiffBlocks(diffLines(prevSrc.text, nextSrc.text))
    return { hasPrev: prev !== undefined, metaLines, blocks }
  }, [revs, open, getDiffSource])

  const toggleOpen = (version: number) => {
    if (open === version) {
      setOpen(null)
    } else {
      setOpen(version)
      setViewMode('diff')
      setExpandedBlocks(new Set())
    }
  }

  const expandBlock = (startIndex: number) => {
    setExpandedBlocks((prev) => {
      const next = new Set(prev)
      next.add(startIndex)
      return next
    })
  }

  const restore = async (rev: number) => {
    if (restoringRev !== null) return
    if (!confirm(t('versions.restoreConfirmFull', { rev }))) return
    setRestoringRev(rev)
    setError('')
    try {
      const restored = await restoreRevision(id, rev, currentVersion)
      onRestored(restored)
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        setError(t('versions.conflictInline'))
        setReload((r) => r + 1)
        onConflict?.()
      } else {
        setError((e as Error).message)
      }
    } finally {
      setRestoringRev(null)
    }
  }

  if (!revs && !error) return <p className="muted">{t('common.loading')}</p>

  return (
    <div className="versions-wrap">
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {revs && revs.length === 0 && <p className="muted">{t('versions.none')}</p>}
      {revs && revs.length > 0 && (
        <ul className="versions">
          {revs.map((r) => {
            const clientLabel = clientNames ? ((r.client_id && clientNames.get(r.client_id)) || t('versions.unknownClient')) : null
            const isOpen = open === r.version
            return (
              <li key={r.version}>
                <button
                  type="button"
                  className="link version-toggle"
                  aria-expanded={isOpen}
                  onClick={() => toggleOpen(r.version)}
                >
                  <span>
                    v{r.version} · {formatTime(r.ts, locale)}
                    {clientLabel !== null && <span className="muted"> · {clientLabel}</span>}
                  </span>
                </button>
                {r.version !== currentVersion && (
                  <button
                    type="button"
                    className="button small"
                    disabled={restoringRev !== null}
                    onClick={() => restore(r.version)}
                  >
                    {restoringRev === r.version ? t('versions.restoring') : t('versions.restore')}
                  </button>
                )}
                {isOpen && (
                  <div className="preview">
                    {getDiffSource && openDiff ? (
                      <>
                        <div className="version-preview-head">
                          <div className="tabs version-preview-tabs" role="tablist" aria-label={t('versions.viewAria')}>
                            <button
                              type="button"
                              role="tab"
                              aria-selected={viewMode === 'diff'}
                              className={viewMode === 'diff' ? 'active' : ''}
                              onClick={() => setViewMode('diff')}
                            >
                              {t('versions.showDiff')}
                            </button>
                            <button
                              type="button"
                              role="tab"
                              aria-selected={viewMode === 'full'}
                              className={viewMode === 'full' ? 'active' : ''}
                              onClick={() => setViewMode('full')}
                            >
                              {t('versions.fullText')}
                            </button>
                          </div>
                          {!openDiff.hasPrev && viewMode === 'diff' && (
                            <span className="muted version-diff-hint">{t('versions.firstVersion')}</span>
                          )}
                        </div>
                        {viewMode === 'full' ? (
                          <div className="version-fulltext">{renderPreview(r)}</div>
                        ) : (
                          <div className="diff-view">
                            {openDiff.metaLines.length > 0 && (
                              <div className="diff-meta-group">
                                {openDiff.metaLines.map((line, i) => (
                                  <DiffLineRow key={`meta-${i}`} line={line} />
                                ))}
                              </div>
                            )}
                            {openDiff.blocks.map((block) =>
                              block.type === 'line' ? (
                                <DiffLineRow key={`line-${block.index}`} line={block.line} />
                              ) : expandedBlocks.has(block.startIndex) ? (
                                block.lines.map((line, i) => (
                                  <DiffLineRow key={`line-${block.startIndex + i}`} line={line} />
                                ))
                              ) : (
                                <button
                                  key={`collapsed-${block.startIndex}`}
                                  type="button"
                                  className="diff-collapse"
                                  onClick={() => expandBlock(block.startIndex)}
                                >
                                  {t('versions.unchangedLines', { count: block.lines.length })}
                                </button>
                              ),
                            )}
                            {openDiff.metaLines.length === 0 && openDiff.blocks.length === 0 && (
                              <p className="muted diff-empty">{t('versions.noContentChanges')}</p>
                            )}
                          </div>
                        )}
                      </>
                    ) : (
                      <div className="version-fulltext">{renderPreview(r)}</div>
                    )}
                  </div>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
