import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_VALUES } from '../src/settingsDefaults.ts'

const SCREENSHOT_DIR = process.env.BLOSSOM_SCREENSHOT_DIR

const MOCK_SESSION = {
  user_id: '01950000-0000-7000-8000-000000000001',
  email: 'jakob@example.com',
  name: 'Jakob',
  role: 'owner',
  csrf_token: 'mock-csrf',
  expires_at: 2_000_000_000_000,
}

interface MockNote {
  id: string
  path: string
  title: string
  body_md: string
  tags: string[]
  source: 'web' | 'android' | 'agent' | 'import'
  created_at: number
  updated_at: number
  version: number
  deleted_at: number | null
}

function createEditorMock(now = Date.now()) {
  const notes = new Map<string, MockNote>([
    [
      'note-1',
      {
        id: 'note-1',
        path: 'Inbox/Tagesnotiz.md',
        title: 'Tagesnotiz',
        body_md: 'Erste Zeile',
        tags: ['alltag'],
        source: 'web',
        created_at: now - 60_000,
        updated_at: now - 30_000,
        version: 1,
        deleted_at: null,
      },
    ],
    [
      'note-2',
      {
        id: 'note-2',
        path: 'Projekte/Blossom.md',
        title: 'Blossom',
        body_md: '# Blossom\n\nProjektübersicht',
        tags: ['projekt'],
        source: 'web',
        created_at: now - 120_000,
        updated_at: now - 40_000,
        version: 1,
        deleted_at: null,
      },
    ],
  ])

  let conflictNextPatch = false
  const patchCalls: { body_md?: string; version?: number }[] = []
  const renameCalls: { id: string; title: string; version?: number }[] = []
  const moveCalls: { ids: string[]; folder: string }[] = []
  const searchCalls: string[] = []

  const toSummary = (n: MockNote) => ({
    id: n.id,
    path: n.path,
    title: n.title,
    tags: n.tags,
    source: n.source,
    updated_at: n.updated_at,
    version: n.version,
    deleted_at: n.deleted_at,
  })

  return {
    notes,
    patchCalls,
    renameCalls,
    moveCalls,
    searchCalls,
    triggerConflictOnce: () => {
      conflictNextPatch = true
    },
    install: async (page: Page) => {
      await page.route('**/api/v1/**', async (route) => {
        const req = route.request()
        const u = new URL(req.url())
        const path = u.pathname

        if (path === '/api/v1/session') return route.fulfill({ json: MOCK_SESSION })
        if (path === '/api/v1/health') {
          return route.fulfill({
            json: { status: 'ok', version: '0.1.0', uptime_secs: 100, embed_model: 'disabled', database: { ok: true } },
          })
        }
        if (path === '/api/v1/settings') {
          return route.fulfill({
            json: { toml: '', version: 1, updated_at: now, values: DEFAULT_VALUES, changed: [], warnings: [] },
          })
        }
        if (path === '/api/v1/settings/schema') return route.fulfill({ json: { sections: [], fields: [] } })
        if (path === '/api/v1/maintenance') {
          return route.fulfill({
            json: {
              possible_duplicates: { items: [], total: 0 },
              possible_conflicts: { items: [], total: 0 },
              expired: { items: [], total: 0 },
              orphan_entities: { items: [], total: 0 },
            },
          })
        }
        if (path === '/api/v1/folders') {
          return route.fulfill({
            json: [
              { path: '', notes: 0, notes_total: 2 },
              { path: 'Inbox', notes: 1, notes_total: 1 },
              { path: 'Projekte', notes: 1, notes_total: 1 },
            ],
          })
        }
        if (path === '/api/v1/folders/list') {
          const folder = u.searchParams.get('path') ?? ''
          const active = [...notes.values()].filter((n) => n.deleted_at === null)
          const list = active.filter((n) => {
            const idx = n.path.lastIndexOf('/')
            return (idx >= 0 ? n.path.slice(0, idx) : '') === folder
          })
          return route.fulfill({ json: { path: folder, folders: [], notes: list.map(toSummary) } })
        }
        if (path === '/api/v1/notes' && req.method() === 'GET') {
          return route.fulfill({ json: [...notes.values()].map(toSummary) })
        }
        if (path === '/api/v1/search') {
          const q = (u.searchParams.get('q') ?? '').trim()
          searchCalls.push(q)
          const hits = [...notes.values()]
            .filter((n) => !q || n.title.toLowerCase().includes(q.toLowerCase()))
            .map((n) => ({
              id: n.id,
              kind: 'note',
              title: n.title,
              path: n.path,
              snippet: '',
              score: 1,
              source: n.source,
            }))
          return route.fulfill({ json: hits })
        }
        if (path === '/api/v1/notes/move' && req.method() === 'POST') {
          const body = req.postDataJSON() as { ids: string[]; folder: string }
          moveCalls.push(body)
          const moved: MockNote[] = []
          for (const id of body.ids) {
            const n = notes.get(id)
            if (!n) continue
            const fname = n.path.split('/').pop() ?? `${n.title}.md`
            n.path = body.folder ? `${body.folder}/${fname}` : fname
            n.version += 1
            n.updated_at = Date.now()
            moved.push(n)
          }
          return route.fulfill({ json: moved })
        }

        const renameMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/rename$/)
        if (renameMatch && req.method() === 'POST') {
          const id = decodeURIComponent(renameMatch[1])
          const body = req.postDataJSON() as { title: string; version?: number }
          renameCalls.push({ id, title: body.title, version: body.version })
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found' } })
          const folder = n.path.includes('/') ? n.path.slice(0, n.path.lastIndexOf('/')) : ''
          n.title = body.title
          n.path = folder ? `${folder}/${body.title}.md` : `${body.title}.md`
          n.version += 1
          n.updated_at = Date.now()
          return route.fulfill({ json: n })
        }

        const noteMatch = path.match(/^\/api\/v1\/notes\/([^/]+)$/)
        if (noteMatch) {
          const id = decodeURIComponent(noteMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found' } })
          if (req.method() === 'GET') return route.fulfill({ json: n })
          if (req.method() === 'PATCH') {
            const patch = req.postDataJSON() as { body_md?: string; version?: number }
            patchCalls.push({ body_md: patch.body_md, version: patch.version })
            if (conflictNextPatch || (patch.version !== undefined && patch.version !== n.version)) {
              if (conflictNextPatch) {
                conflictNextPatch = false
                n.version += 1
                n.body_md = 'Server-Fassung'
              }
              return route.fulfill({
                status: 409,
                json: { error: 'conflict', message: 'Version mismatch', current_version: n.version },
              })
            }
            if (patch.body_md !== undefined) n.body_md = patch.body_md
            n.version += 1
            n.updated_at = Date.now()
            return route.fulfill({ json: n })
          }
          if (req.method() === 'DELETE') {
            n.deleted_at = Date.now()
            n.version += 1
            return route.fulfill({ json: n })
          }
        }
        if (path.endsWith('/suggestions')) {
          return route.fulfill({ json: { based_on: 0, tags: [], folder: null, links: [] } })
        }
        if (path.startsWith('/api/v1/graph/node/')) {
          return route.fulfill({ json: { nodes: [], edges: [], truncated: false, clusters: [] } })
        }
        return route.fulfill({ status: 404, json: { error: 'unhandled', message: path } })
      })
    },
  }
}

test('desktop editor: title rename, shortcuts, list enter, [[ autocomplete, preview, Ctrl+S & 409 diff', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createEditorMock()
  await mock.install(page)

  await page.goto('/n/note-1')
  const titleInput = page.locator('.title-input')
  await expect(titleInput).toHaveValue('Tagesnotiz', { timeout: 15_000 })

  // 1. Titel ändern + Enter springt in den Text & speichert per /rename
  await titleInput.fill('Wochenplan')
  await titleInput.press('Enter')
  await expect.poll(() => mock.renameCalls.some((r) => r.title === 'Wochenplan')).toBe(true)
  await expect(page.locator('.editor .cm-editor')).toHaveClass(/cm-focused/)

  // 2. Breadcrumb öffnet „Verschieben nach…“-Picker
  await page.locator('.note-folder-crumb').click()
  await expect(page.locator('.fs-picker')).toBeVisible()
  await page.locator('.fs-picker-row', { hasText: 'Projekte' }).click()
  await page.locator('.fs-picker-footer .button.primary').click()
  await expect(page.locator('.note-folder-crumb')).toContainText('Projekte')
  expect(mock.moveCalls.some((m) => m.ids.includes('note-1') && m.folder === 'Projekte')).toBe(true)

  // 3. Formatierung per Shortcuts + Listen-Fortsetzung bei Enter
  const cm = page.locator('.editor .cm-content')
  await cm.click()
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Aufgabe eins')
  await page.keyboard.press('Control+Shift+x')
  await expect(cm).toContainText('- [ ] Aufgabe eins')
  await page.keyboard.press('Control+Shift+x')
  await expect(cm).toContainText('- [x] Aufgabe eins')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Aufgabe zwei')
  await expect(cm).toContainText('- [ ] Aufgabe zwei')

  // Strg+K fügt Link ein (öffnet NICHT CommandPalette)
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter') // beendet leere Aufgabe
  await page.keyboard.press('Control+k')
  await expect(page.locator('.cmd-modal')).toHaveCount(0)
  await expect(cm).toContainText('[Link](https://)')

  // Strg+B fett
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Control+b')
  await expect(cm).toContainText('**Text**')

  // 4. [[ Autocomplete (entprellt 200ms) -> setzt [[Titel]]
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('[[Blos')
  const completion = page.locator('.cm-tooltip-autocomplete li', { hasText: 'Blossom' })
  await expect(completion).toBeVisible({ timeout: 5000 })
  await completion.click()
  await expect(cm).toContainText('[[Blossom]]')

  // 5. Strg+S speichert sofort
  await page.keyboard.press('Control+s')
  await expect(page.locator('.save-state')).toHaveText('Gespeichert')

  // 6. Strg+E schaltet auf Vorschau mit anklickbarem [[Blossom]]-Link
  await page.keyboard.press('Control+e')
  await expect(page.locator('.note-preview')).toBeVisible()
  await expect(page.locator('.note-preview strong')).toContainText('Text')
  await expect(page.locator('.note-preview .md-wikilink', { hasText: 'Blossom' })).toBeVisible()

  // Zurück in Schreiben-Modus & 409 Konflikt prüfen („Meine Version behalten“ + Diff)
  await page.keyboard.press('Control+e')
  await expect(page.locator('.editor .cm-content')).toBeVisible()
  mock.triggerConflictOnce()
  await page.locator('.editor .cm-content').click()
  await page.keyboard.press('End')
  await page.keyboard.type(' lokal')
  await page.keyboard.press('Control+s')

  const banner = page.locator('.note-conflict-banner')
  await expect(banner).toBeVisible()
  await banner.getByRole('button', { name: 'Diff anzeigen' }).click()
  await expect(banner.locator('.note-conflict-diff')).toBeVisible()
  await banner.getByRole('button', { name: 'Meine Version behalten' }).click()
  await expect(page.locator('.save-state')).toHaveText('Gespeichert')
  expect(mock.patchCalls.at(-1)?.version).toBe(mock.notes.get('note-1')!.version - 1)

  // Klick auf Wikilink in der Vorschau öffnet Zielnotiz
  await page.keyboard.press('Control+e')
  await page.locator('.note-preview .md-wikilink', { hasText: 'Blossom' }).click()
  await expect(page).toHaveURL(/\/n\/note-2$/)
})

test.describe('mobile editor (390x844, touch)', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true })

  test('formatting toolbar, >=16px font, visualViewport, no overflow & delete in menu', async ({ page }) => {
    const mock = createEditorMock()
    await mock.install(page)

    await page.goto('/n/note-1')
    await expect(page.locator('.title-input')).toHaveValue('Tagesnotiz', { timeout: 15_000 })
    await expect(page.locator('.editor .cm-editor')).toBeVisible({ timeout: 15_000 })

    // Schriftgröße >= 16px gegen iOS-Zoom
    const fontSize = await page
      .locator('.editor .cm-editor')
      .evaluate((el) => parseFloat(getComputedStyle(el).fontSize))
    expect(fontSize).toBeGreaterThanOrEqual(16)

    // Kein horizontales Scrollen
    const noOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
    expect(noOverflow).toBe(true)

    // Formatierungsleiste sichtbar mit allen geforderten Tasten >= 44px
    const tb = page.locator('.editor-toolbar')
    await expect(tb).toBeVisible()
    for (const label of ['Fett', 'Kursiv', 'Link einfügen', 'Liste', 'Aufgabe', 'Überschrift', 'Einrücken', 'Ausrücken', 'Rückgängig', 'Wiederholen', 'Vorschau']) {
      const btn = tb.getByRole('button', { name: label })
      await expect(btn).toBeVisible()
      const box = await btn.boundingBox()
      expect(Math.round(box?.height ?? 0)).toBeGreaterThanOrEqual(44)
      expect(Math.round(box?.width ?? 0)).toBeGreaterThanOrEqual(44)
    }

    // visualViewport: Bildschirmtastatur klebt Formatierungsleiste direkt über Tastatur
    await page.evaluate(() => {
      const vv = window.visualViewport
      if (!vv) return
      Object.defineProperty(vv, 'height', { configurable: true, get: () => 544 })
      Object.defineProperty(vv, 'offsetTop', { configurable: true, get: () => 0 })
      vv.dispatchEvent(new Event('resize'))
    })
    await expect(tb).toHaveClass(/kb-open/)
    const kbBottom = await tb.evaluate((el) => getComputedStyle(el).bottom)
    expect(kbBottom).toBe('300px')
    await page.evaluate(() => {
      const vv = window.visualViewport
      if (!vv) return
      Object.defineProperty(vv, 'height', { configurable: true, get: () => 844 })
      vv.dispatchEvent(new Event('resize'))
    })
    await expect(tb).not.toHaveClass(/kb-open/)

    // Tippen auf Formatierungstasten formatiert im Editor
    await page.locator('.editor .cm-content').tap()
    await tb.getByRole('button', { name: 'Aufgabe' }).tap()
    await expect(page.locator('.editor .cm-content')).toContainText('- [ ] Erste Zeile')

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/mobile-editor-toolbar-390x844.png` })
    }

    // Vorschau über Leiste umschalten
    await tb.getByRole('button', { name: 'Vorschau' }).tap()
    await expect(page.locator('.note-preview .md-task-item')).toBeVisible()
    await tb.getByRole('button', { name: 'Vorschau' }).tap()

    // Löschen liegt im „⋯“-Menü statt als Einzelknopf
    await expect(page.locator('.note-head').getByRole('button', { name: 'Löschen' })).toHaveCount(0)
    await page.getByRole('button', { name: 'Aktionen für Notiz' }).tap()
    await expect(page.locator('.fs-menu')).toBeVisible()
    await page.locator('.fs-menu-item', { hasText: 'Löschen' }).tap()
    await expect(page.locator('.toast')).toContainText('Notiz gelöscht')
    await expect(page).toHaveURL(/\/f\/Inbox$/)
  })
})
