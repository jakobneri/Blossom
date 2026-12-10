import { useEffect, useMemo, useState } from 'react'
import { api, getSymbolLabel, type CodeSymbolHit, type FolderEntry, type SearchHit } from '../api.ts'
import { linkProps, navigate, openInNewWindow, type Route } from '../router.ts'
import { useDebounced } from '../hooks.ts'
import { useI18n, type TranslationKey } from '../i18n.tsx'
import { ChevronDownIcon, ChevronRightIcon, CloseIcon, ExternalLinkIcon, PlusIcon, SearchIcon } from './Icons.tsx'
import { PixelIcon, type PixelIconName } from './PixelIcons.tsx'
import Snippet from './Snippet.tsx'

interface TreeNode {
  name: string
  path: string
  count: number
  children: TreeNode[]
}

interface RailNavItem {
  num: string
  icon: PixelIconName
  labelKey: TranslationKey
  tipKey: TranslationKey
  page: Route['page']
  route: Route
}

const RAIL_NAV: RailNavItem[] = [
  {
    num: '01',
    icon: 'notes',
    labelKey: 'nav.notes',
    tipKey: 'nav.notesTip',
    page: 'folder',
    route: { page: 'folder', path: '' },
  },
  {
    num: '02',
    icon: 'graph',
    labelKey: 'nav.graph',
    tipKey: 'nav.graphTip',
    page: 'graph',
    route: { page: 'graph' },
  },
  {
    num: '03',
    icon: 'code',
    labelKey: 'nav.code',
    tipKey: 'nav.codeTip',
    page: 'codes',
    route: { page: 'codes' },
  },
  {
    num: '04',
    icon: 'knowledge',
    labelKey: 'nav.knowledge',
    tipKey: 'nav.knowledgeTip',
    page: 'knowledge',
    route: { page: 'knowledge' },
  },
  {
    num: '05',
    icon: 'maintenance',
    labelKey: 'nav.maintenance',
    tipKey: 'nav.maintenanceTip',
    page: 'maintenance',
    route: { page: 'maintenance' },
  },
  {
    num: '06',
    icon: 'stats',
    labelKey: 'nav.stats',
    tipKey: 'nav.statsTip',
    page: 'stats',
    route: { page: 'stats' },
  },
  {
    num: '07',
    icon: 'settings',
    labelKey: 'nav.settings',
    tipKey: 'nav.settingsTip',
    page: 'settings',
    route: { page: 'settings' },
  },
]

function buildTree(entries: FolderEntry[], locale: string): TreeNode {
  const root: TreeNode = { name: '', path: '', count: 0, children: [] }
  const byPath = new Map<string, TreeNode>([['', root]])
  for (const e of [...entries].sort((a, b) => a.path.localeCompare(b.path, locale))) {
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
  maintenanceBadge = 0,
  onChanged,
}: {
  route: Route
  version: number
  maintenanceBadge?: number
  onChanged: () => void
}) {
  const { locale, t } = useI18n()
  const [folders, setFolders] = useState<FolderEntry[]>([])
  useEffect(() => {
    api.folders().then(setFolders).catch(() => setFolders([]))
  }, [version])
  const tree = useMemo(() => buildTree(folders, locale), [folders, locale])
  const current = route.page === 'folder' ? route.path : null

  const activeNav =
    route.page === 'note' || route.page === 'entity'
      ? 'folder'
      : route.page === 'code' || route.page === 'codes'
        ? 'codes'
        : route.page

  const newNote = async () => {
    const folder = current ?? 'Inbox'
    const n = await api.createNote({ title: t('common.newNoteTitle'), path: folder ? `${folder}/` : '' })
    onChanged()
    navigate({ page: 'note', id: n.id })
  }

  return (
    <aside className="sidebar">
      <div className="rail-section">
        <span className="term-section-head">{t('nav.section')}</span>
      </div>
      <nav className="rail-nav" aria-label={t('nav.aria')}>
        {RAIL_NAV.map((item) => {
          const isActive = activeNav === item.page
          const badge =
            item.page === 'folder' && tree.count > 0
              ? `[${String(tree.count).padStart(2, '0')}]`
              : item.page === 'graph'
                ? '3D'
                : item.page === 'maintenance' && maintenanceBadge > 0
                  ? String(maintenanceBadge)
                  : null
          return (
            <div key={item.num} className="rail-item-wrap">
              <a
                className={isActive ? 'active' : ''}
                data-tip={t(item.tipKey)}
                data-tip-pos="right"
                {...linkProps(item.route)}
              >
                <span className="rail-num">{item.num}</span>
                <PixelIcon name={item.icon} />
                <span className="rail-label">{t(item.labelKey)}</span>
                {badge && (
                  <span
                    className={`rail-badge${item.page === 'maintenance' && maintenanceBadge > 0 ? ' warn nav-badge' : ''}`}
                    aria-label={
                      item.page === 'maintenance' && maintenanceBadge > 0
                        ? t('nav.maintAria', { count: maintenanceBadge })
                        : undefined
                    }
                  >
                    {badge}
                  </span>
                )}
              </a>
              <button
                type="button"
                className="rail-popout"
                onClick={() => openInNewWindow(item.route)}
                aria-label={`${t(item.labelKey)}: ${t('nav.openNewWindow')}`}
                data-tip={t('nav.openNewWindow')}
                data-tip-pos="right"
              >
                <ExternalLinkIcon size={12} />
              </button>
            </div>
          )
        })}
      </nav>

      <div className="rail-controls">
        <Search />
        <button
          className="button primary block"
          onClick={newNote}
          data-tip={t('nav.newNoteTip', { folder: current || 'Inbox' })}
          data-tip-pos="right"
        >
          <PlusIcon size={13} />
          <span>{t('nav.newNoteBtn')}</span>
        </button>
      </div>

      <div className="rail-section">
        <span className="term-section-head">{t('nav.folders')}</span>
        {tree.count > 0 && <span className="rail-count">[{String(tree.count).padStart(2, '0')}]</span>}
      </div>

      <div className="tree">
        <a
          className={`tree-row${current === '' ? ' active' : ''}`}
          data-tip={t('nav.allFoldersTip')}
          data-tip-pos="right"
          {...linkProps({ page: 'folder', path: '' })}
        >
          <span>{t('nav.allFolders')}</span>
          <span className="count">{tree.count ? `[${tree.count}]` : ''}</span>
        </a>
        {tree.children.map((c) => (
          <Folder key={c.path} node={c} current={current} depth={0} />
        ))}
      </div>

      <div className="rail-footer sidebar-footer">
        <div className="rail-item-wrap">
          <a
            className={`trash-link${route.page === 'trash' ? ' active' : ''}`}
            data-tip={t('nav.trashTip')}
            data-tip-pos="right"
            {...linkProps({ page: 'trash' })}
          >
            <span className="rail-num">--</span>
            <PixelIcon name="trash" />
            <span className="rail-label">{t('nav.trash')}</span>
          </a>
          <button
            type="button"
            className="rail-popout"
            onClick={() => openInNewWindow({ page: 'trash' })}
            aria-label={`${t('nav.trash')}: ${t('nav.openNewWindow')}`}
            data-tip={t('nav.openNewWindow')}
            data-tip-pos="right"
          >
            <ExternalLinkIcon size={12} />
          </button>
        </div>
      </div>
    </aside>
  )
}

function Folder({ node, current, depth }: { node: TreeNode; current: string | null; depth: number }) {
  const { t } = useI18n()
  const inside = current !== null && (current === node.path || current.startsWith(`${node.path}/`))
  // Ohne Klick offen, solange der aktuelle Ordner darin liegt.
  const [toggled, setToggled] = useState<boolean | null>(null)
  const open = toggled ?? inside
  const setOpen = (f: (o: boolean) => boolean) => setToggled(f(open))
  return (
    <>
      <div className={`tree-row${current === node.path ? ' active' : ''}`} style={{ paddingLeft: `${0.6 + depth * 0.85}rem` }}>
        {node.children.length > 0 ? (
          <button
            className="twisty"
            onClick={() => setOpen((o) => !o)}
            aria-label={open ? t('nav.collapse') : t('nav.expand')}
            data-tip={open ? t('nav.collapseTip') : t('nav.expandTip')}
            data-tip-pos="right"
          >
            {open ? <ChevronDownIcon size={13} /> : <ChevronRightIcon size={13} />}
          </button>
        ) : (
          <span className="twisty" />
        )}
        <a {...linkProps({ page: 'folder', path: node.path })} title={node.path}>
          {node.name}
        </a>
        <span className="count">{node.count ? `[${node.count}]` : ''}</span>
      </div>
      {open && node.children.map((c) => <Folder key={c.path} node={c} current={current} depth={depth + 1} />)}
    </>
  )
}

function Search() {
  const { locale, t } = useI18n()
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
      <div className="term-search-wrap">
        <span className="term-search-prompt" aria-hidden="true">
          <SearchIcon size={13} />
        </span>
        <input
          type="search"
          placeholder={t('common.search')}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              if (hits?.[0]) open(hits[0])
              else if (codeHits?.[0]) openCode(codeHits[0])
            }
            if (e.key === 'Escape') setQ('')
          }}
          aria-label={t('nav.searchAria')}
        />
        {q && (
          <button
            type="button"
            className="term-search-clear"
            onClick={() => setQ('')}
            aria-label={t('nav.searchClear')}
            data-tip={t('nav.searchClear')}
            data-tip-pos="right"
          >
            <CloseIcon size={13} />
          </button>
        )}
      </div>
      {hits && codeHits && (
        <ul className="hits">
          {hits.length === 0 && codeHits.length === 0 && <li className="muted">{t('nav.noHits')}</li>}
          {hits.map((h) => (
            <li key={h.id}>
              <button onClick={() => open(h)}>
                <span className={`kind kind-${h.kind}`}>{h.kind === 'note' ? t('nav.hitNote') : t('nav.hitKnowledge')}</span>
                <strong>{h.title}</strong>
                {h.path && <small className="muted">{h.path}</small>}
                <Snippet text={h.snippet} />
              </button>
            </li>
          ))}
          {codeHits.length > 0 && (
            <>
              <li className="hits-group">{t('nav.hitCodeGroup')}</li>
              {codeHits.map((c) => {
                const sub = [c.graph_name, c.source_file].filter(Boolean).join(' · ')
                return (
                  <li key={`code:${c.graph_id}:${c.key}`}>
                    <button onClick={() => openCode(c)}>
                      <span className={`kind kind-${c.kind}`}>{getSymbolLabel(c.kind, locale)}</span>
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
