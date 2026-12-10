import { useEffect, useState } from 'react'
import { api, type Graph, type Note, type NoteSuggestions } from '../api.ts'
import Versions from '../components/Versions.tsx'
import { useI18n, type TranslationKey } from '../i18n.tsx'
import { linkProps, type Route } from '../router.ts'

type Group = { title: string; items: { id: string; label: string; route: Route; detail?: string | null }[] }

/** Nachbarn aus `/graph/node/note/{id}/neighbors` nach Beziehung gruppieren. */
function group(note: Note, g: Graph, t: (k: TranslationKey) => string): Group[] {
  const byId = new Map(g.nodes.map((n) => [n.id, n]))
  const groups: Record<string, Group> = {
    out: { title: t('details.out'), items: [] },
    in: { title: t('details.in'), items: [] },
    mentions: { title: t('details.mentions'), items: [] },
    similar: { title: t('details.similar'), items: [] },
    other: { title: t('details.other'), items: [] },
  }
  const seen = new Set<string>()
  for (const e of g.edges) {
    const outgoing = e.src === note.id
    if (!outgoing && e.dst !== note.id) continue
    const other = byId.get(outgoing ? e.dst : e.src)
    if (!other) continue
    const key =
      e.relation === 'links_to' ? (outgoing ? 'out' : 'in') : e.relation === 'mentions' ? 'mentions' : e.relation === 'similar' ? 'similar' : 'other'
    if (seen.has(key + other.id)) continue
    seen.add(key + other.id)
    const route: Route =
      other.kind === 'note'
        ? { page: 'note', id: other.id }
        : other.kind === 'entity'
          ? { page: 'entity', id: other.id }
          : other.kind === 'code'
            ? { page: 'code', id: other.id }
            : { page: 'knowledge', focus: other.id }
    groups[key].items.push({
      id: other.id,
      label: other.label,
      route,
      detail: key === 'other' ? e.relation : key === 'similar' ? `${Math.round(e.weight * 100)} %` : other.detail,
    })
  }
  return Object.values(groups).filter((x) => x.items.length)
}

/** Übernimmt einen Vorschlag in die geöffnete Notiz. */
export interface Apply {
  tag: (tag: string) => void
  folder: (folder: string) => void
  link: (title: string) => void
}

export default function NoteDetails({
  note,
  onRestored,
  onConflict,
  initialTab = 'links',
  initialRestoreError,
  apply,
}: {
  note: Note
  onRestored: () => void
  onConflict?: () => void
  initialTab?: 'links' | 'versions'
  initialRestoreError?: string
  apply?: Apply
}) {
  const { t } = useI18n()
  const [tab, setTab] = useState<'links' | 'versions'>(initialTab)
  return (
    <aside className="details">
      <div className="tabs">
        <button className={tab === 'links' ? 'active' : ''} onClick={() => setTab('links')}>
          {t('details.linksTab')}
        </button>
        <button className={tab === 'versions' ? 'active' : ''} onClick={() => setTab('versions')}>
          {t('details.versionsTab')}
        </button>
      </div>
      {tab === 'links' ? (
        <>
          {apply && <Suggestions note={note} apply={apply} />}
          <Links note={note} />
        </>
      ) : (
        <Versions
          id={note.id}
          currentVersion={note.version}
          loadRevisions={api.noteRevisions}
          restoreRevision={api.restoreNote}
          onRestored={onRestored}
          onConflict={onConflict}
          initialError={initialRestoreError}
          getDiffSource={(r) => ({
            text: r.snapshot.body_md,
            meta: [
              { label: t('details.metaTitle'), value: r.snapshot.title },
              { label: t('details.metaPath'), value: r.snapshot.path },
              { label: t('details.metaTags'), value: (r.snapshot.tags ?? []).map((tag) => `#${tag}`).join(', ') },
              { label: t('details.metaStatus'), value: r.snapshot.deleted_at ? t('details.deleted') : '' },
            ],
          })}
          renderPreview={(r) => (
            <>
              <strong>{r.snapshot.title}</strong>
              {r.snapshot.deleted_at ? ` (${t('details.deleted')})` : ''}
              {'\n'}
              {r.snapshot.body_md}
            </>
          )}
        />
      )}
    </aside>
  )
}

/** Vorschläge aus ähnlichen Notizen (nur mit Embeddings). */
function Suggestions({ note, apply }: { note: Note; apply: Apply }) {
  const { t } = useI18n()
  const [s, setS] = useState<NoteSuggestions | null>(null)
  useEffect(() => {
    let stale = false
    api
      .noteSuggestions(note.id)
      .then((r) => !stale && setS(r))
      .catch(() => !stale && setS(null))
    return () => {
      stale = true
    }
  }, [note])
  if (!s || (!s.tags.length && !s.folder && !s.links.length)) return null
  return (
    <section className="detail-group suggest">
      <h4>{t('details.suggestions')}</h4>
      <p className="muted small">
        {s.based_on === 1 ? t('details.basedOnOne') : t('details.basedOnMany', { count: s.based_on })}
      </p>
      {s.tags.length > 0 && (
        <div className="chips">
          {s.tags.map((tag) => (
            <button key={tag.tag} className="chip" title={t('details.tagInSimilar', { count: tag.notes })} onClick={() => apply.tag(tag.tag)}>
              + #{tag.tag}
            </button>
          ))}
        </div>
      )}
      {s.folder && (
        <button className="chip" title={t('details.folderSimilarTip', { count: s.folder.notes })} onClick={() => apply.folder(s.folder!.path)}>
          {t('details.moveToFolder', { path: s.folder.path || t('details.topLevel') })}
        </button>
      )}
      {s.links.length > 0 && (
        <ul>
          {s.links.map((l) => (
            <li key={l.id}>
              <a {...linkProps({ page: 'note', id: l.id })}>{l.title}</a>
              <small className="muted"> {Math.round(l.similarity * 100)} %</small>{' '}
              <button className="button small" title={t('details.insertLinkTip', { title: l.title })} onClick={() => apply.link(l.title)}>
                {t('details.linkBtn')}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function Links({ note }: { note: Note }) {
  const { t } = useI18n()
  const [groups, setGroups] = useState<Group[] | null>(null)
  // Nach jedem Speichern neu laden (Links und Entitäten ändern sich mit dem Text).
  useEffect(() => {
    let stale = false
    api
      .neighbors('note', note.id, 1)
      .then((g) => !stale && setGroups(group(note, g, t)))
      .catch(() => !stale && setGroups([]))
    return () => {
      stale = true
    }
  }, [note, t])
  if (!groups) return <p className="muted">{t('common.loading')}</p>
  if (!groups.length) return <p className="muted">{t('details.noLinks')}</p>
  return (
    <>
      {groups.map((g) => (
        <section key={g.title} className="detail-group">
          <h4>{g.title}</h4>
          <ul>
            {g.items.map((i) => (
              <li key={i.id}>
                <a {...linkProps(i.route)}>{i.label}</a>
                {i.detail && <small className="muted"> {i.detail}</small>}
              </li>
            ))}
          </ul>
        </section>
      ))}
    </>
  )
}


