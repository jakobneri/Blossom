import { useEffect, useMemo, useRef, useState } from 'react'
import { api, getSymbolLabel, type CodeSymbolHit, type SearchHit } from '../api.ts'
import { useDebounced } from '../hooks.ts'
import { useI18n } from '../i18n.tsx'
import { navigate, type Route } from '../router.ts'
import { useSettings } from '../settings.tsx'
import { THEME_PRESETS } from '../theme.ts'
import { CloseIcon, SearchIcon } from './Icons.tsx'

interface PaletteItem {
  id: string
  group: string
  badge: string
  title: string
  meta?: string
  run: () => void | Promise<void>
}

export default function CommandPalette({
  open,
  onClose,
  onNewNote,
}: {
  open: boolean
  onClose: () => void
  onNewNote: () => void | Promise<void>
}) {
  if (!open) return null
  return <CommandPaletteDialog onClose={onClose} onNewNote={onNewNote} />
}

function CommandPaletteDialog({
  onClose,
  onNewNote,
}: {
  onClose: () => void
  onNewNote: () => void | Promise<void>
}) {
  const { setThemePreset } = useSettings()
  const { locale, t } = useI18n()
  const [query, setQuery] = useState('')
  const [selectedIdx, setSelectedIdx] = useState(0)
  const [remote, setRemote] = useState<{ term: string; hits: SearchHit[]; codeHits: CodeSymbolHit[] } | null>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const term = useDebounced(query.trim(), 200)

  useEffect(() => {
    const id = setTimeout(() => inputRef.current?.focus(), 10)
    return () => clearTimeout(id)
  }, [])

  useEffect(() => {
    if (!term) return
    let stale = false
    const notesReq = api.search(term).catch(() => [] as SearchHit[])
    const codeReq =
      term.length >= 2
        ? api.searchCodeSymbols(term, { limit: 6 }).catch(() => [] as CodeSymbolHit[])
        : Promise.resolve([] as CodeSymbolHit[])
    Promise.all([notesReq, codeReq]).then(([hits, codeHits]) => {
      if (!stale) setRemote({ term, hits: hits.slice(0, 8), codeHits: codeHits.slice(0, 6) })
    })
    return () => {
      stale = true
    }
  }, [term])

  const items = useMemo<PaletteItem[]>(() => {
    const q = query.trim().toLowerCase()
    const out: PaletteItem[] = []

    if (term && remote?.term === term) {
      for (const h of remote.hits) {
        out.push({
          id: `hit:${h.kind}:${h.id}`,
          group: h.kind === 'note' ? t('cmd.groupNotes') : t('cmd.groupKnowledge'),
          badge: h.kind === 'note' ? t('cmd.badgeNote') : t('cmd.badgeKnowledge'),
          title: h.title,
          meta: h.path ?? '',
          run: () => navigate(h.kind === 'note' ? { page: 'note', id: h.id } : { page: 'knowledge', focus: h.id }),
        })
      }
      for (const c of remote.codeHits) {
        out.push({
          id: `code:${c.graph_id}:${c.key}`,
          group: t('cmd.groupCode'),
          badge: getSymbolLabel(c.kind, locale).toUpperCase(),
          title: c.label,
          meta: [c.graph_name, c.source_file].filter(Boolean).join(' · '),
          run: () => navigate({ page: 'code', id: c.graph_id, symbol: c.key }),
        })
      }
    }

    const navActions: { label: string; hint: string; route: Route }[] = [
      { label: t('cmd.openNotes'), hint: t('cmd.badgeView'), route: { page: 'folder', path: '' } },
      { label: t('cmd.openGraph'), hint: t('cmd.badgeView'), route: { page: 'graph' } },
      { label: t('cmd.openCodes'), hint: t('cmd.badgeView'), route: { page: 'codes' } },
      { label: t('cmd.openKnowledge'), hint: t('cmd.badgeView'), route: { page: 'knowledge' } },
      { label: t('cmd.openMaintenance'), hint: t('cmd.badgeView'), route: { page: 'maintenance' } },
      { label: t('cmd.openStats'), hint: t('cmd.badgeView'), route: { page: 'stats' } },
      { label: t('cmd.openSettings'), hint: t('cmd.badgeView'), route: { page: 'settings' } },
      { label: t('cmd.openTrash'), hint: t('cmd.badgeView'), route: { page: 'trash' } },
    ]

    const staticActions: PaletteItem[] = [
      {
        id: 'act:new-note',
        group: t('cmd.groupActions'),
        badge: t('cmd.badgeNew'),
        title: t('cmd.newNote'),
        meta: 'INBOX/',
        run: onNewNote,
      },
      ...navActions.map((n) => ({
        id: `nav:${n.label}`,
        group: t('cmd.groupNav'),
        badge: t('cmd.badgeGo'),
        title: n.label,
        meta: n.hint,
        run: () => navigate(n.route),
      })),
      ...THEME_PRESETS.map((p) => ({
        id: `theme:${p.id}`,
        group: t('cmd.groupTheme'),
        badge: p.isLight ? t('cmd.badgeLight') : t('cmd.badgeDark'),
        title: t('cmd.themePrefix', { name: p.name }),
        meta: t(`theme.${p.id}.sub`),
        run: () => setThemePreset(p.id),
      })),
    ]

    for (const a of staticActions) {
      if (!q || a.title.toLowerCase().includes(q) || a.group.toLowerCase().includes(q) || (a.meta ?? '').toLowerCase().includes(q)) {
        out.push(a)
      }
    }

    return out
  }, [query, term, remote, onNewNote, setThemePreset, locale, t])

  const activeIdx = Math.min(selectedIdx, Math.max(0, items.length - 1))

  const execute = (item: PaletteItem) => {
    onClose()
    void item.run()
  }

  let lastGroup = ''

  return (
    <div
      className="cmd-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={t('cmd.title')}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose()
      }}
    >
      <div className="cmd-modal">
        <div className="cmd-header">
          <span className="term-section-head">{t('cmd.title')}</span>
          <span className="cmd-hint">{t('cmd.hint')}</span>
        </div>
        <div className="term-search-wrap">
          <span className="term-search-prompt" aria-hidden="true">
            <SearchIcon size={13} />
          </span>
          <input
            ref={inputRef}
            type="text"
            value={query}
            placeholder={t('cmd.placeholder')}
            aria-label={t('cmd.searchAria')}
            onChange={(e) => {
              setQuery(e.target.value)
              setSelectedIdx(0)
            }}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.preventDefault()
                onClose()
              } else if (e.key === 'ArrowDown') {
                e.preventDefault()
                setSelectedIdx((i) => (items.length ? (i + 1) % items.length : 0))
              } else if (e.key === 'ArrowUp') {
                e.preventDefault()
                setSelectedIdx((i) => (items.length ? (i - 1 + items.length) % items.length : 0))
              } else if (e.key === 'Enter' && items[activeIdx]) {
                e.preventDefault()
                execute(items[activeIdx])
              }
            }}
          />
          {query && (
            <button
              type="button"
              className="term-search-clear"
              onClick={() => setQuery('')}
              aria-label={t('cmd.clearInput')}
              data-tip={t('cmd.clearInput')}
            >
              <CloseIcon size={13} />
            </button>
          )}
        </div>
        <div className="cmd-list" role="listbox">
          {items.length === 0 ? (
            <div className="muted" style={{ padding: '10px 8px' }}>
              {t('cmd.noResults', { query })}
            </div>
          ) : (
            items.map((item, idx) => {
              const showGroup = item.group !== lastGroup
              lastGroup = item.group
              return (
                <div key={item.id}>
                  {showGroup && <div className="cmd-group-label">── {item.group}</div>}
                  <button
                    type="button"
                    role="option"
                    aria-selected={idx === activeIdx}
                    className={`cmd-item${idx === activeIdx ? ' selected' : ''}`}
                    onMouseEnter={() => setSelectedIdx(idx)}
                    onClick={() => execute(item)}
                  >
                    <span className="cmd-item-main">
                      <span className="badge">{item.badge}</span>
                      <span className="cmd-item-title">{item.title}</span>
                    </span>
                    {item.meta && <span className="cmd-item-meta">{item.meta}</span>}
                  </button>
                </div>
              )
            })
          )}
        </div>
      </div>
    </div>
  )
}
