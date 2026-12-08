import { useEffect, useMemo, useState } from 'react'
import { api, SYMBOL_LABELS, type CodeSymbolHit, type FolderEntry, type SearchHit } from '../api.ts'
import { linkProps, navigate, type Route } from '../router.ts'
import { useDebounced } from '../hooks.ts'
import Snippet from './Snippet.tsx'

interface TreeNode {
  name: string
  path: string
  count: number
  children: TreeNode[]
}

function buildTree(entries: FolderEntry[]): TreeNode {
  const root: TreeNode = { name: '', path: '', count: 0, children: [] }
  const byPath = new Map<string, TreeNode>([['', root]])
  for (const e of [...entries].sort((a, b) => a.path.localeCompare(b.path, 'de'))) {
    if (!e.path) {
      root.count = e.notes_total
      continue
    }
    const parts = e.path.split('/')
    let parent = root
    for (let i = 0; i < parts.length; i++) {
      const p = parts.slice(0, i + 1).join('/')
      let node = byPath.get(p)
      if (!node) {
        node = { name: parts[i], path: p, count: 0, children: [] }
        byPath.set(p, node)
        parent.children.push(node)
      }
      parent = node
    }
    parent.count = e.notes_total
  }
  return root
}

export default function Sidebar({
  route,
  version,
  onChanged,
}: {
  route: Route
  version: number
  onChanged: () => void
}) {
  const [folders, setFolders] = useState<FolderEntry[]>([])
  useEffect(() => {
    api.folders().then(setFolders).catch(() => setFolders([]))
  }, [version])
  const tree = useMemo(() => buildTree(folders), [folders])
  const current = route.page === 'folder' ? route.path : null

  const newNote = async () => {
    const folder = current ?? 'Inbox'
    const n = await api.createNote({ title: 'Neue Notiz', path: folder ? `${folder}/` : '' })
    onChanged()
    navigate({ page: 'note', id: n.id })
  }

  return (
    <aside className="sidebar">
      <Search />
      <button className="button primary block" onClick={newNote}>
        + Neue Notiz
      </button>
      <div className="tree">
        <a className={`tree-row${current === '' ? ' active' : ''}`} {...linkProps({ page: 'folder', path: '' })}>
          <span>Alle Ordner</span>
          <span className="count">{tree.count || ''}</span>
        </a>
        {tree.children.map((c) => (
          <Folder key={c.path} node={c} current={current} depth={0} />
        ))}
      </div>
      <div className="sidebar-footer">
        <a className={`tree-row trash-link${route.page === 'trash' ? ' active' : ''}`} {...linkProps({ page: 'trash' })}>
          <span>Papierkorb</span>
        </a>
      </div>
    </aside>
  )
}

function Folder({ node, current, depth }: { node: TreeNode; current: string | null; depth: number }) {
  const inside = current !== null && (current === node.path || current.startsWith(`${node.path}/`))
  // Ohne Klick offen, solange der aktuelle Ordner darin liegt.
  const [toggled, setToggled] = useState<boolean | null>(null)
  const open = toggled ?? inside
  const setOpen = (f: (o: boolean) => boolean) => setToggled(f(open))
  return (
    <>
      <div className={`tree-row${current === node.path ? ' active' : ''}`} style={{ paddingLeft: `${0.5 + depth * 0.9}rem` }}>
        {node.children.length > 0 ? (
          <button className="twisty" onClick={() => setOpen((o) => !o)} aria-label={open ? 'Zuklappen' : 'Aufklappen'}>
            {open ? '▾' : '▸'}
          </button>
        ) : (
          <span className="twisty" />
        )}
        <a {...linkProps({ page: 'folder', path: node.path })}>{node.name}</a>
        <span className="count">{node.count || ''}</span>
      </div>
      {open && node.children.map((c) => <Folder key={c.path} node={c} current={current} depth={depth + 1} />)}
    </>
  )
}

function Search() {
  const [q, setQ] = useState('')
  const [result, setResult] = useState<{ term: string; hits: SearchHit[]; codeHits: CodeSymbolHit[] } | null>(null)
  const term = useDebounced(q.trim(), 250)
  useEffect(() => {
    if (!term) return
    let stale = false
    const notesReq = api.search(term).catch(() => [] as SearchHit[])
    const codeReq =
      term.length >= 2
        ? api.searchCodeSymbols(term, { limit: 5 }).catch(() => [] as CodeSymbolHit[])
        : Promise.resolve([] as CodeSymbolHit[])
    Promise.all([notesReq, codeReq]).then(([hits, codeHits]) => {
      if (!stale) setResult({ term, hits, codeHits: codeHits.slice(0, 5) })
    })
    return () => {
      stale = true
    }
  }, [term])
  const active = q.trim() && result?.term === term ? result : null
  const hits = active?.hits ?? null
  const codeHits = active?.codeHits ?? null

  const open = (h: SearchHit) => {
    setQ('')
    navigate(h.kind === 'note' ? { page: 'note', id: h.id } : { page: 'knowledge', focus: h.id })
  }

  const openCode = (c: CodeSymbolHit) => {
    setQ('')
    navigate({ page: 'code', id: c.graph_id, symbol: c.key })
  }

  return (
    <div className="search">
      <input
        type="search"
        placeholder="Suchen …"
        value={q}
        onChange={(e) => setQ(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            if (hits?.[0]) open(hits[0])
            else if (codeHits?.[0]) openCode(codeHits[0])
          }
          if (e.key === 'Escape') setQ('')
        }}
        aria-label="Suchen"
      />
      {hits && codeHits && (
        <ul className="hits">
          {hits.length === 0 && codeHits.length === 0 && <li className="muted">Nichts gefunden</li>}
          {hits.map((h) => (
            <li key={h.id}>
              <button onClick={() => open(h)}>
                <span className={`kind kind-${h.kind}`}>{h.kind === 'note' ? 'Notiz' : 'Wissen'}</span>
                <strong>{h.title}</strong>
                {h.path && <small className="muted">{h.path}</small>}
                <Snippet text={h.snippet} />
              </button>
            </li>
          ))}
          {codeHits.length > 0 && (
            <>
              <li className="hits-group">Code</li>
              {codeHits.map((c) => {
                const sub = [c.graph_name, c.source_file].filter(Boolean).join(' · ')
                return (
                  <li key={`code:${c.graph_id}:${c.key}`}>
                    <button onClick={() => openCode(c)}>
                      <span className={`kind kind-${c.kind}`}>{SYMBOL_LABELS[c.kind] ?? 'Symbol'}</span>
                      <strong>{c.label}</strong>
                      {sub && <small className="muted">{sub}</small>}
                    </button>
                  </li>
                )
              })}
            </>
          )}
        </ul>
      )}
    </div>
  )
}
