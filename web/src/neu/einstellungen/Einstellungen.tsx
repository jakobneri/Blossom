// Einstellungen der neuen Oberfläche: Übersicht in Worten, zehn Bereiche, Suche nach Reglern, Vorschau der Felder.
import { useEffect, useState, type ReactNode } from 'react'
import { errorText } from '../kern/api.ts'
import { navigate, usePath } from '../kern/router.ts'
import { applyTokens, cssTokens, reducesMotion } from '../kern/tokens.ts'
import { isDark, isEvening } from '../kern/zeit.ts'
import { text, type TextKey } from '../texte/index.ts'
import { AREAS, isArea, summary, type Area } from './bereiche.ts'
import { useSettings, type SettingsApi } from './daten.ts'
import Agenten from './Agenten.tsx'
import Datei from './Datei.tsx'
import { onlyUnknownKeys } from './fehlt.ts'
import Felder from './Felder.tsx'
import { ITEMS, type AreaId, type Item } from './posten.tsx'
import { findItems } from './suche.ts'
import Import from './Import.tsx'
import Protokoll from './Protokoll.tsx'
import Update from './Update.tsx'
import Server, { loadHealth, serverSummary, type Health } from './Server.tsx'
import { loadUploadedFonts } from '../kern/eigene-schriften.ts'
import { FontsContext, useFonts } from './Schriften.tsx'
import Pflege from './Pflege.tsx'
import Sichern from './Sichern.tsx'
import Speichern from './Speichern.tsx'
import Passkeys from './Passkeys.tsx'
import Team from './Team.tsx'
import Verbunden from './Verbunden.tsx'
import { statSentences } from './statistik.ts'
import { stats } from './netz2.ts'
import Verlauf from './Verlauf.tsx'
import type { Stats } from './s2-typen.ts'
import Vorschau from './Vorschau.tsx'
import './einstellungen.css'

const BASE = 'einstellungen'

export default function Einstellungen() {
  const c = useSettings()
  const path = usePath()
  const fonts = useFonts()
  const [query, setQuery] = useState('')
  const [health, setHealth] = useState<Health | null>(null)
  const areaId = path.split('/')[1] ?? ''

  useEffect(() => {
    let active = true
    loadHealth().then((h) => active && setHealth(h), () => undefined)
    return () => {
      active = false
    }
  }, [])

  // Entwurf sofort auf die ganze Seite anwenden: Farben, Schriften, Bewegung, Tag und Abend.
  const [now] = useState(() => new Date())
  const systemDark = matchMedia('(prefers-color-scheme: dark)').matches
  const systemReduced = matchMedia('(prefers-reduced-motion: reduce)').matches
  const evening = isEvening(now, c.ui.time)
  const dark = isDark(now, c.ui.time, systemDark)
  useEffect(() => {
    if (c.data) {
      applyTokens(document.documentElement, cssTokens(c.ui, dark, systemReduced), dark)
      loadUploadedFonts(c.ui.fonts)
    }
  }, [c.data, c.ui, dark, systemReduced])

  if (!c.data) {
    if (c.error) return <p className="message" role="alert">{errorText(text('kern.load'), c.error)}</p>
    return <p className="message">{text('kern.loading')}</p>
  }

  const area = isArea(areaId) ? AREAS.find((a) => a.id === areaId) : undefined
  const hits = findItems(query, ITEMS)
  const still = reducesMotion(c.ui.motion, systemReduced)

  return (
    <FontsContext value={[fonts[0], async () => { await fonts[1](); await c.reload() }, fonts[2]]}>
    <div className="settings" data-still={still || undefined}>
      <div className="settings-main">
        <header>
          <nav aria-label={text('einstellungen.title')} className="crumbs">
            <button type="button" className="link" onClick={() => navigate('')}>{text('einstellungen.back')}</button>
          </nav>
          <h1>{area ? text(area.title) : text(health ? (health.status === 'ok' ? 'einstellungen.ok' : 'einstellungen.degraded') : 'einstellungen.title')}</h1>
          <SaveLine c={c} />
        </header>
        <input
          type="search"
          className="find"
          placeholder={text('einstellungen.find')}
          aria-label={text('einstellungen.find')}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className="cols">
          <nav className="areas" aria-label={text('einstellungen.areas')}>
            {AREAS.map((a) => (
              <button key={a.id} type="button" aria-current={a.id === areaId || undefined} onClick={() => { setQuery(''); navigate(`${BASE}/${a.id}`) }}>
                {text(a.title)}
              </button>
            ))}
          </nav>
          <div className="content" id="inhalt">
            {query.trim() ? (
              <Results c={c} hits={hits} query={query} />
            ) : area ? (
              <AreaView c={c} area={area} />
            ) : (
              <Overview c={c} health={health} />
            )}
          </div>
        </div>
      </div>
      <aside className="settings-aside" aria-hidden={false}>
        <Vorschau ui={c.ui} evening={evening} dark={dark} label={text('einstellungen.preview')} />
      </aside>
    </div>
    </FontsContext>
  )
}

function SaveLine({ c }: { c: SettingsApi }) {
  let line: string | null = null
  if (c.conflict) line = text('einstellungen.conflict')
  else if (c.save === 'error' && onlyUnknownKeys(c.error)) line = text('einstellungen.unknown_key')
  else if (c.save === 'error') line = errorText(text('einstellungen.saving'), c.error)
  else if (c.save === 'saving') line = text('einstellungen.saving_now')
  else if (c.save === 'saved') line = text('einstellungen.saved')
  return (
    <p className="saveline" role="status" aria-live="polite">
      {line ?? '\u00a0'}
    </p>
  )
}

function Overview({ c, health }: { c: SettingsApi; health: Health | null }) {
  const serverLine = health ? serverSummary(health) : ''
  const [numbers, setNumbers] = useState<Stats | null>(null)
  useEffect(() => {
    let active = true
    stats().then((s) => active && setNumbers(s), () => undefined)
    return () => {
      active = false
    }
  }, [])
  return (
    <nav className="overview" aria-label={text('einstellungen.title')}>
      {numbers && (
        <p className="stats">{statSentences(numbers).join(' ')}</p>
      )}
      <div className="recent">
        <Verlauf c={c} limit={2} />
      </div>
      {AREAS.map((a) => (
        <button key={a.id} type="button" onClick={() => navigate(`${BASE}/${a.id}`)}>
          <b>{text(a.title)}</b>
          <span>{summary(a.id, c.ui, c.editor, c.data?.changed ?? [], serverLine)}</span>
        </button>
      ))}
    </nav>
  )
}

function Group({ title, children }: { title: TextKey; children: ReactNode }) {
  return (
    <section className="group">
      <h2>{text(title)}</h2>
      {children}
    </section>
  )
}

function itemsByGroup(area: AreaId): [TextKey, Item[]][] {
  const out: [TextKey, Item[]][] = []
  for (const item of ITEMS.filter((i) => i.area === area)) {
    const last = out[out.length - 1]
    if (last && last[0] === item.group) last[1].push(item)
    else out.push([item.group, [item]])
  }
  return out
}

function AreaView({ c, area }: { c: SettingsApi; area: Area }) {
  switch (area.id) {
    case 'felder':
      return <Felder c={c} />
    case 'speichern':
      return (
        <>
          {itemsByGroup('speichern').map(([title, items]) => (
            <Group key={title} title={title}>
              {items.map((i) => i.render(c))}
            </Group>
          ))}
          <Group title="einstellungen.group.rules">
            <Speichern c={c} />
          </Group>
        </>
      )
    case 'server':
      return (
        <>
          <Server />
          <Group title="einstellungen.update.title">
            <Update />
          </Group>
          <Group title="einladung.passkey.title">
            <Passkeys />
          </Group>
        </>
      )
    case 'agenten':
      return (
        <>
          <Agenten c={c} />
          <Group title="einstellungen.audit.title">
            <Protokoll />
          </Group>
        </>
      )
    case 'sichern':
      return (
        <>
          <Sichern c={c} />
          <Group title="einstellungen.import.title">
            <Import />
          </Group>
        </>
      )
    case 'pflege':
      return <Pflege />
    case 'team':
      return (
        <>
          <Team />
          <Group title="einladung.remote.title">
            <Verbunden />
          </Group>
        </>
      )
    case 'datei':
      return (
        <>
          <Datei c={c} />
          <Group title="einstellungen.history">
            <Verlauf c={c} />
          </Group>
        </>
      )
    default:
  }
  const groups = itemsByGroup(area.id)
  if (area.later || !groups.length) return <p className="hint">{text('einstellungen.later')}</p>
  return (
    <>
      {groups.map(([title, items]) => (
        <Group key={title} title={title}>
          {items.map((i) => i.render(c))}
        </Group>
      ))}
    </>
  )
}

function Results({ c, hits, query }: { c: SettingsApi; hits: Item[]; query: string }) {
  if (!hits.length) return <p className="hint">{text('einstellungen.find_none', { query: query.trim() })}</p>
  return (
    <>
      {hits.map((item) => {
        const area = AREAS.find((a) => a.id === item.area)
        return (
          <section key={item.id} className="group">
            <p className="quiet">
              {area && text(area.title)} · {text(item.group)}
            </p>
            {item.render(c)}
          </section>
        )
      })}
    </>
  )
}
