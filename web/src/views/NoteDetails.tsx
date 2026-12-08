import { useEffect, useState } from 'react'
import { api, formatTime, type Graph, type Note, type NoteSuggestions, type Revision } from '../api.ts'
import { linkProps, type Route } from '../router.ts'

type Group = { title: string; items: { id: string; label: string; route: Route; detail?: string | null }[] }

/** Nachbarn aus `/graph/node/note/{id}/neighbors` nach Beziehung gruppieren. */
function group(note: Note, g: Graph): Group[] {
  const byId = new Map(g.nodes.map((n) => [n.id, n]))
  const groups: Record<string, Group> = {
    out: { title: 'Verlinkt', items: [] },
    in: { title: 'Rückverweise', items: [] },
    mentions: { title: 'Entitäten', items: [] },
    similar: { title: 'Ähnlich', items: [] },
    other: { title: 'Weitere Beziehungen', items: [] },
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

export default function NoteDetails({ note, onRestored, apply }: { note: Note; onRestored: () => void; apply?: Apply }) {
  const [tab, setTab] = useState<'links' | 'versions'>('links')
  return (
    <aside className="details">
      <div className="tabs">
        <button className={tab === 'links' ? 'active' : ''} onClick={() => setTab('links')}>
          Verbindungen
        </button>
        <button className={tab === 'versions' ? 'active' : ''} onClick={() => setTab('versions')}>
          Versionen
        </button>
      </div>
      {tab === 'links' ? (
        <>
          {apply && <Suggestions note={note} apply={apply} />}
          <Links note={note} />
        </>
      ) : (
        <Versions note={note} onRestored={onRestored} />
      )}
    </aside>
  )
}

/** Vorschläge aus ähnlichen Notizen (nur mit Embeddings). */
function Suggestions({ note, apply }: { note: Note; apply: Apply }) {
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
      <h4>Vorschläge</h4>
      <p className="muted small">Aus {s.based_on === 1 ? 'einer ähnlichen Notiz' : `${s.based_on} ähnlichen Notizen`}</p>
      {s.tags.length > 0 && (
        <div className="chips">
          {s.tags.map((t) => (
            <button key={t.tag} className="chip" title={`in ${t.notes} ähnlichen Notizen`} onClick={() => apply.tag(t.tag)}>
              + #{t.tag}
            </button>
          ))}
        </div>
      )}
      {s.folder && (
        <button className="chip" title={`${s.folder.notes} ähnliche Notizen liegen dort`} onClick={() => apply.folder(s.folder!.path)}>
          → nach {s.folder.path || 'oberste Ebene'} verschieben
        </button>
      )}
      {s.links.length > 0 && (
        <ul>
          {s.links.map((l) => (
            <li key={l.id}>
              <a {...linkProps({ page: 'note', id: l.id })}>{l.title}</a>
              <small className="muted"> {Math.round(l.similarity * 100)} %</small>{' '}
              <button className="button small" title={`[[${l.title}]] am Ende einfügen`} onClick={() => apply.link(l.title)}>
                verlinken
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function Links({ note }: { note: Note }) {
  const [groups, setGroups] = useState<Group[] | null>(null)
  // Nach jedem Speichern neu laden (Links und Entitäten ändern sich mit dem Text).
  useEffect(() => {
    let stale = false
    api
      .neighbors('note', note.id, 1)
      .then((g) => !stale && setGroups(group(note, g)))
      .catch(() => !stale && setGroups([]))
    return () => {
      stale = true
    }
  }, [note])
  if (!groups) return <p className="muted">Lädt …</p>
  if (!groups.length) return <p className="muted">Noch keine Verbindungen. Mit [[ verlinkst du andere Notizen.</p>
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

function Versions({ note, onRestored }: { note: Note; onRestored: () => void }) {
  const [revs, setRevs] = useState<Revision<Note>[] | null>(null)
  const [open, setOpen] = useState<number | null>(null)
  useEffect(() => {
    api.noteRevisions(note.id).then((r) => setRevs([...r].sort((a, b) => b.version - a.version)))
  }, [note.id, note.version])

  const restore = async (rev: number) => {
    if (!confirm(`Version ${rev} wiederherstellen? Der aktuelle Stand bleibt als Version erhalten.`)) return
    try {
      await api.restoreNote(note.id, rev, note.version)
      onRestored()
    } catch (e) {
      alert((e as Error).message)
    }
  }

  if (!revs) return <p className="muted">Lädt …</p>
  return (
    <ul className="versions">
      {revs.map((r) => (
        <li key={r.version}>
          <button className="link" onClick={() => setOpen(open === r.version ? null : r.version)}>
            v{r.version} · {formatTime(r.ts)}
          </button>
          {r.version !== note.version && (
            <button className="button small" onClick={() => restore(r.version)}>
              Wiederherstellen
            </button>
          )}
          {open === r.version && (
            <pre className="preview">
              <strong>{r.snapshot.title}</strong>
              {r.snapshot.deleted_at ? ' (gelöscht)' : ''}
              {'\n'}
              {r.snapshot.body_md}
            </pre>
          )}
        </li>
      ))}
    </ul>
  )
}
