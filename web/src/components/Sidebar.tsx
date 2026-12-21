import { useEffect, useMemo, useState } from 'react'
import { api, getSymbolLabel, type CodeSymbolHit, type SearchHit } from '../api.ts'
import { linkProps, navigate, openInNewWindow, type Route } from '../router.ts'
import { useDebounced } from '../hooks.ts'
import { useI18n, type TranslationKey } from '../i18n.tsx'
import Tree from '../fs/Tree.tsx'
import { folderOf } from '../fs/types.ts'
import type { FsUi } from '../fs/useFsUi.ts'
import { CloseIcon, ExternalLinkIcon, FolderPlusIcon, PlusIcon, SearchIcon } from './Icons.tsx'
import { PixelIcon, type PixelIconName } from './PixelIcons.tsx'
import Snippet from './Snippet.tsx'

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

export default function Sidebar({
  route,
  version,
  maintenanceBadge = 0,
  fsUi,
}: {
  route: Route
  version: number
  maintenanceBadge?: number
  fsUi: FsUi
}) {
  const { t } = useI18n()
  const totalCount = useMemo(() => {
    const root = fsUi.folders.find((f) => f.path === '')
    if (root) return root.notes_total
    return fsUi.folders
      .filter((f) => !f.path.includes('/'))
      .reduce((sum, f) => sum + f.notes_total, 0)
  }, [fsUi.folders])

  const current = route.page === 'folder' ? route.path : null
  const targetFolder =
    current !== null
      ? current
      : route.page === 'note' && fsUi.activeNotePath
        ? folderOf(fsUi.activeNotePath)
        : 'Inbox'
  const targetParentForFolder = current ?? ''

  const activeNav =
    route.page === 'note' || route.page === 'entity'
      ? 'folder'
      : route.page === 'code' || route.page === 'codes'
        ? 'codes'
        : route.page

  return (
    <aside className="sidebar">
      <div className="rail-section">
        <span className="term-section-head">{t('nav.section')}</span>
      </div>
      <nav className="rail-nav" aria-label={t('nav.aria')}>
        {RAIL_NAV.map((item) => {
          const isActive = activeNav === item.page
          const badge =
            item.page === 'folder' && totalCount > 0
              ? `[${String(totalCount).padStart(2, '0')}]`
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
        <div className="sidebar-actions">
          <button
            type="button"
            className="button primary sidebar-new-note write-action"
            onClick={() => fsUi.startCreate('note', targetFolder, 'tree')}
            data-tip={t('nav.newNoteTip', { folder: targetFolder || 'Inbox' })}
            data-tip-pos="right"
          >
            <PlusIcon size={13} />
            <span>{t('nav.newNoteBtn')}</span>
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={() => fsUi.startCreate('folder', targetParentForFolder, 'tree')}
            aria-label={t('folder.newFolder')}
            title="Neuer Ordner (Strg+Umschalt+N)"
          >
            <FolderPlusIcon size={14} />
          </button>
          <button
            type="button"
            className={`icon-btn sidebar-select-btn${fsUi.selectionMode ? ' active' : ''}`}
            aria-label={fsUi.selectionMode ? 'Auswahl beenden' : 'Mehrere auswählen'}
            aria-pressed={fsUi.selectionMode}
            title="Mehrere auswählen"
            onClick={fsUi.toggleSelectionMode}
          >
            ✓
          </button>
        </div>
      </div>

      <div className="rail-section">
        <span className="term-section-head">{t('nav.folders')}</span>
        {totalCount > 0 && <span className="rail-count">[{String(totalCount).padStart(2, '0')}]</span>}
      </div>

      <Tree route={route} version={version} fsUi={fsUi} />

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
