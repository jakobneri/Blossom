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
  revisions: { version: number; ts: number; deleted_at: number | null; path: string; title: string; body_md: string }[]
}

function slugify(title: string): string {
  return title.trim().replace(/[/:\\?#*"<>|]/g, '-') || 'Notiz'
}

function folderOf(path: string): string {
  const i = path.lastIndexOf('/')
  return i < 0 ? '' : path.slice(0, i)
}

function fileNameOf(path: string): string {
  const i = path.lastIndexOf('/')
  return i < 0 ? path : path.slice(i + 1)
}

function createFsMock(now = Date.now()) {
  let seq = 100
  const explicitFolders = new Set<string>(['Inbox', 'Projekte', 'Projekte/Alpha', 'Archiv'])
  const notes = new Map<string, MockNote>([
    [
      'n-1',
      {
        id: 'n-1',
        path: 'Inbox/Willkommen.md',
        title: 'Willkommen',
        body_md: 'Erste Notiz',
        tags: ['start'],
        source: 'web',
        created_at: now - 300_000,
        updated_at: now - 200_000,
        version: 1,
        deleted_at: null,
        revisions: [
          { version: 1, ts: now - 300_000, deleted_at: null, path: 'Inbox/Willkommen.md', title: 'Willkommen', body_md: 'Erste Notiz' },
        ],
      },
    ],
    [
      'n-2',
      {
        id: 'n-2',
        path: 'Projekte/Notiz 2.md',
        title: 'Notiz 2',
        body_md: 'Zweite Notiz',
        tags: [],
        source: 'web',
        created_at: now - 250_000,
        updated_at: now - 150_000,
        version: 1,
        deleted_at: null,
        revisions: [
          { version: 1, ts: now - 250_000, deleted_at: null, path: 'Projekte/Notiz 2.md', title: 'Notiz 2', body_md: 'Zweite Notiz' },
        ],
      },
    ],
    [
      'n-10',
      {
        id: 'n-10',
        path: 'Projekte/Notiz 10.md',
        title: 'Notiz 10',
        body_md: 'Zehnte Notiz',
        tags: [],
        source: 'web',
        created_at: now - 240_000,
        updated_at: now - 140_000,
        version: 1,
        deleted_at: null,
        revisions: [
          { version: 1, ts: now - 240_000, deleted_at: null, path: 'Projekte/Notiz 10.md', title: 'Notiz 10', body_md: 'Zehnte Notiz' },
        ],
      },
    ],
    [
      'n-alpha',
      {
        id: 'n-alpha',
        path: 'Projekte/Alpha/Konzept.md',
        title: 'Konzept',
        body_md: 'Alpha Konzept',
        tags: ['alpha'],
        source: 'web',
        created_at: now - 220_000,
        updated_at: now - 120_000,
        version: 1,
        deleted_at: null,
        revisions: [
          { version: 1, ts: now - 220_000, deleted_at: null, path: 'Projekte/Alpha/Konzept.md', title: 'Konzept', body_md: 'Alpha Konzept' },
        ],
      },
    ],
  ])

  const moveNoteRequests: { ids: string[]; folder: string }[] = []
  const moveFolderRequests: { from: string; to: string }[] = []
  const renameNoteRequests: { id: string; title: string }[] = []
  const deleteFolderRequests: { path: string; recursive: boolean }[] = []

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

  const buildFolders = () => {
    const active = [...notes.values()].filter((n) => n.deleted_at === null)
    const map = new Map<string, { notes: number; notes_total: number }>()
    const ensure = (f: string) => {
      let cur = f
      while (cur) {
        if (!map.has(cur)) map.set(cur, { notes: 0, notes_total: 0 })
        cur = folderOf(cur)
      }
    }
    for (const f of explicitFolders) ensure(f)
    for (const n of active) {
      const f = folderOf(n.path)
      if (!f) continue
      ensure(f)
      let first = true
      let cur = f
      while (cur) {
        const entry = map.get(cur)!
        if (first) entry.notes += 1
        entry.notes_total += 1
        first = false
        cur = folderOf(cur)
      }
    }
    const entries = [{ path: '', notes: active.filter((n) => !n.path.includes('/')).length, notes_total: active.length }]
    for (const [p, c] of [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
      entries.push({ path: p, ...c })
    }
    return entries
  }

  const freePath = (desired: string, excludeId?: string): string => {
    const livePaths = new Set(
      [...notes.values()].filter((n) => n.deleted_at === null && n.id !== excludeId).map((n) => n.path),
    )
    if (!livePaths.has(desired)) return desired
    const base = desired.replace(/\.md$/, '')
    let i = 2
    while (livePaths.has(`${base} (${i}).md`)) i += 1
    return `${base} (${i}).md`
  }

  const pushRev = (n: MockNote) => {
    n.revisions.push({
      version: n.version,
      ts: n.updated_at,
      deleted_at: n.deleted_at,
      path: n.path,
      title: n.title,
      body_md: n.body_md,
    })
  }

  return {
    notes,
    explicitFolders,
    moveNoteRequests,
    moveFolderRequests,
    renameNoteRequests,
    deleteFolderRequests,
    install: async (page: Page) => {
      await page.route('**/api/v1/**', async (route) => {
        const req = route.request()
        const u = new URL(req.url())
        const path = u.pathname

        if (path === '/api/v1/session') return route.fulfill({ json: MOCK_SESSION })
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
        if (path === '/api/v1/graph') return route.fulfill({ json: { nodes: [], edges: [], truncated: false, clusters: [] } })

        if (path === '/api/v1/folders' && req.method() === 'GET') {
          return route.fulfill({ json: buildFolders() })
        }
        if (path === '/api/v1/folders' && req.method() === 'POST') {
          const body = req.postDataJSON() as { path: string }
          const p = body.path.trim().replace(/^\/+|\/+$/g, '')
          if (!p || p.includes('..')) {
            return route.fulfill({ status: 422, json: { error: 'validation', message: 'Ungültiger Pfad' } })
          }
          explicitFolders.add(p)
          return route.fulfill({ status: 201, json: p })
        }
        if (path === '/api/v1/folders' && req.method() === 'DELETE') {
          const target = u.searchParams.get('path') ?? ''
          const recursive = u.searchParams.get('recursive') === 'true'
          deleteFolderRequests.push({ path: target, recursive })
          const active = [...notes.values()].filter(
            (n) => n.deleted_at === null && (n.path.startsWith(`${target}/`)),
          )
          if (!recursive && active.length > 0) {
            return route.fulfill({ status: 409, json: { error: 'conflict', message: 'folder is not empty' } })
          }
          const ts = Date.now()
          for (const n of active) {
            n.deleted_at = ts
            n.updated_at = ts
            n.version += 1
            pushRev(n)
          }
          for (const f of [...explicitFolders]) {
            if (f === target || f.startsWith(`${target}/`)) explicitFolders.delete(f)
          }
          return route.fulfill({ status: 204, body: '' })
        }

        if (path === '/api/v1/folders/move' && req.method() === 'POST') {
          const body = req.postDataJSON() as { from: string; to: string }
          moveFolderRequests.push(body)
          if (body.to === body.from || body.to.startsWith(`${body.from}/`)) {
            return route.fulfill({ status: 422, json: { error: 'validation', message: 'Ziel im eigenen Unterbaum' } })
          }
          let count = 0
          for (const n of notes.values()) {
            if (n.deleted_at === null && n.path.startsWith(`${body.from}/`)) {
              const rest = n.path.slice(body.from.length + 1)
              n.path = freePath(`${body.to}/${rest}`, n.id)
              n.version += 1
              n.updated_at = Date.now()
              pushRev(n)
              count += 1
            }
          }
          for (const f of [...explicitFolders]) {
            if (f === body.from || f.startsWith(`${body.from}/`)) {
              explicitFolders.delete(f)
              const rest = f.slice(body.from.length)
              explicitFolders.add(`${body.to}${rest}`)
            }
          }
          return route.fulfill({ json: { path: body.to, notes: count } })
        }

        if (path === '/api/v1/folders/list' && req.method() === 'GET') {
          const folder = u.searchParams.get('path') ?? ''
          const all = buildFolders()
          const subFolders = all.filter((f) => f.path !== '' && folderOf(f.path) === folder)
          const folderNotes = [...notes.values()]
            .filter((n) => n.deleted_at === null && folderOf(n.path) === folder)
            .map(toSummary)
          return route.fulfill({ json: { path: folder, folders: subFolders, notes: folderNotes } })
        }

        if (path === '/api/v1/notes' && req.method() === 'GET') {
          const folder = u.searchParams.get('folder')
          const recursive = u.searchParams.get('recursive') === 'true'
          const includeDeleted = u.searchParams.get('include_deleted') === 'true'
          const list = [...notes.values()].filter((n) => {
            if (!includeDeleted && n.deleted_at !== null) return false
            if (folder !== null) {
              if (recursive) return folder === '' || n.path.startsWith(`${folder}/`)
              return folderOf(n.path) === folder
            }
            return true
          })
          return route.fulfill({ json: list.map(toSummary) })
        }

        if (path === '/api/v1/notes' && req.method() === 'POST') {
          const body = req.postDataJSON() as { title: string; path?: string; body_md?: string; tags?: string[] }
          const id = `n-${++seq}`
          const ts = Date.now()
          const rawPath = (body.path ?? '').trim()
          const folder = rawPath === '/' ? '' : rawPath.endsWith('/') ? rawPath.slice(0, -1) : rawPath ? folderOf(rawPath) : 'Inbox'
          const desired = folder ? `${folder}/${slugify(body.title)}.md` : `${slugify(body.title)}.md`
          const finalPath = freePath(desired)
          const note: MockNote = {
            id,
            path: finalPath,
            title: body.title,
            body_md: body.body_md ?? '',
            tags: body.tags ?? [],
            source: 'web',
            created_at: ts,
            updated_at: ts,
            version: 1,
            deleted_at: null,
            revisions: [{ version: 1, ts, deleted_at: null, path: finalPath, title: body.title, body_md: body.body_md ?? '' }],
          }
          notes.set(id, note)
          return route.fulfill({ status: 201, json: note })
        }

        if (path === '/api/v1/notes/move' && req.method() === 'POST') {
          const body = req.postDataJSON() as { ids: string[]; folder: string }
          moveNoteRequests.push(body)
          const moved: MockNote[] = []
          for (const id of body.ids) {
            const n = notes.get(id)
            if (!n) continue
            const fname = fileNameOf(n.path)
            const desired = body.folder ? `${body.folder}/${fname}` : fname
            n.path = freePath(desired, n.id)
            n.version += 1
            n.updated_at = Date.now()
            pushRev(n)
            moved.push(n)
          }
          return route.fulfill({ json: moved })
        }

        if (path === '/api/v1/search' && req.method() === 'GET') {
          const q = (u.searchParams.get('q') ?? '').trim().toLowerCase()
          const hits = [...notes.values()]
            .filter((n) => n.deleted_at === null && (!q || n.title.toLowerCase().includes(q) || n.body_md.toLowerCase().includes(q)))
            .map((n) => ({
              id: n.id,
              kind: 'note',
              title: n.title,
              path: n.path,
              snippet: n.body_md.slice(0, 60),
              score: 1,
              source: n.source,
            }))
          return route.fulfill({ json: hits })
        }

        const renameMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/rename$/)
        if (renameMatch && req.method() === 'POST') {
          const id = decodeURIComponent(renameMatch[1])
          const body = req.postDataJSON() as { title: string; version?: number }
          renameNoteRequests.push({ id, title: body.title })
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (body.version !== undefined && body.version !== n.version) {
            return route.fulfill({ status: 409, json: { error: 'conflict', message: 'Version mismatch' } })
          }
          n.title = body.title
          const folder = folderOf(n.path)
          const desired = folder ? `${folder}/${slugify(body.title)}.md` : `${slugify(body.title)}.md`
          n.path = freePath(desired, n.id)
          n.version += 1
          n.updated_at = Date.now()
          pushRev(n)
          return route.fulfill({ json: n })
        }

        const noteMatch = path.match(/^\/api\/v1\/notes\/([^/]+)$/)
        if (noteMatch) {
          const id = decodeURIComponent(noteMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (req.method() === 'GET') return route.fulfill({ json: n })
          if (req.method() === 'DELETE') {
            n.deleted_at = Date.now()
            n.updated_at = n.deleted_at
            n.version += 1
            pushRev(n)
            return route.fulfill({ json: n })
          }
          if (req.method() === 'PATCH') {
            const p = req.postDataJSON() as { title?: string; body_md?: string; path?: string }
            if (p.title !== undefined) n.title = p.title
            if (p.body_md !== undefined) n.body_md = p.body_md
            if (p.path !== undefined) n.path = p.path
            n.version += 1
            n.updated_at = Date.now()
            pushRev(n)
            return route.fulfill({ json: n })
          }
        }

        const revMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/revisions$/)
        if (revMatch) {
          const id = decodeURIComponent(revMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          return route.fulfill({
            json: n.revisions.map((r) => ({
              version: r.version,
              ts: r.ts,
              client_id: null,
              snapshot: { ...n, ...r },
            })),
          })
        }

        const restoreMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/revisions\/(\d+)\/restore$/)
        if (restoreMatch && req.method() === 'POST') {
          const id = decodeURIComponent(restoreMatch[1])
          const rev = Number(restoreMatch[2])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          const target = n.revisions.find((r) => r.version === rev)
          if (!target) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Rev not found' } })
          n.deleted_at = target.deleted_at
          n.title = target.title
          n.body_md = target.body_md
          n.path = freePath(target.path, n.id)
          n.version += 1
          n.updated_at = Date.now()
          pushRev(n)
          return route.fulfill({ json: n })
        }

        if (path.startsWith('/api/v1/notes/') && path.endsWith('/suggestions')) {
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

for (const vp of [
  { name: 'desktop', width: 1280, height: 800, hasTouch: false },
  { name: 'mobile', width: 390, height: 844, hasTouch: true },
] as const) {
  test.describe(`fs flows without drag, right-click or shortcuts (${vp.name})`, () => {
    test.use({ viewport: { width: vp.width, height: vp.height }, hasTouch: vp.hasTouch })

    test('create folder, create note, rename, move via picker, multi-select move, delete folder with undo', async ({
      page,
    }) => {
      const mock = createFsMock()
      await mock.install(page)
      await page.goto('/')

      const isMobile = vp.name === 'mobile'

      // Keine horizontale Überlauf-Scrollleiste auf beiden Viewports
      const noOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
      expect(noOverflow).toBe(true)

      if (isMobile) {
        // Schublade über Knopf oben links öffnen und Größe >= 44px prüfen
        await page.locator('.menu-toggle').click()
        await expect(page.locator('.sidebar')).toBeVisible()
        const rowBox = await page.locator('.tree-row').first().boundingBox()
        expect(rowBox?.height ?? 0).toBeGreaterThanOrEqual(44)
        const inboxBox = await page.locator('.tree-row[data-tree-key="folder:Inbox"]').boundingBox()
        expect(inboxBox?.height ?? 0).toBeGreaterThanOrEqual(44)
        expect(inboxBox?.height ?? 0).toBeLessThan(64)
        const moreBtn = page.locator('.tree-row[data-tree-key="folder:Inbox"] .tree-more')
        await expect(moreBtn).toBeVisible()
        const moreBox = await moreBtn.boundingBox()
        expect(Math.round(moreBox?.height ?? 0)).toBeGreaterThanOrEqual(44)
        expect(Math.round(moreBox?.width ?? 0)).toBeGreaterThanOrEqual(44)

        // Inbox zuerst, dann natürliche Sortierung
        const labels = await page.locator('.tree [role="treeitem"] .tree-label').allTextContents()
        expect(labels[1]).toBe('Inbox')

        if (SCREENSHOT_DIR) {
          await page.screenshot({ path: `${SCREENSHOT_DIR}/mobile-tree-drawer-390x844.png` })
        }

        // Aktionsmenü per „⋯“-Knopf öffnen → Bottom Sheet Screenshot
        await page.locator('.tree-row[data-tree-key="folder:Projekte"] .tree-more').click()
        await expect(page.locator('.fs-menu')).toBeVisible()
        if (SCREENSHOT_DIR) {
          await page.screenshot({ path: `${SCREENSHOT_DIR}/mobile-action-menu-390x844.png` })
        }
        await page.locator('.fs-menu-cancel').click()
        // Schublade schließen, um FolderView zu testen
        await page.locator('.sidebar-backdrop').click({ position: { x: 365, y: 200 } })
      }

      // 1. Ordner anlegen (inline, ohne Dialog, ohne Shortcuts)
      if (isMobile) {
        await page.locator('.folder-fab').click()
        await page.locator('.folder-fab-menu button', { hasText: /ORDNER/i }).click()
      } else {
        await page.locator('.folder-page').getByRole('button', { name: /^ORDNER$/i }).click()
      }
      const newFolderInput = page.getByRole('textbox', { name: 'Neuer Ordner' })
      await expect(newFolderInput).toBeFocused()
      await newFolderInput.fill('Ideen')
      if (isMobile) {
        await page.getByRole('button', { name: 'Bestätigen' }).tap()
      } else {
        await page.getByRole('button', { name: 'Bestätigen' }).click()
      }
      await expect(page.locator('.cards.folders')).toContainText('Ideen')
      await expect(page.locator('.toast')).toContainText('Ordner „Ideen“ erstellt')
      await page.locator('.toast', { hasText: 'Ordner „Ideen“ erstellt' }).locator('.toast-close').click()

      // 2. Notiz anlegen (inline)
      if (isMobile) {
        await page.locator('.folder-fab').click()
        await page.locator('.folder-fab-menu button', { hasText: /NEUE NOTIZ/i }).click()
      } else {
        await page.locator('.folder-page').getByRole('button', { name: /^NEUE NOTIZ$/i }).click()
      }
      const newNoteInput = page.getByRole('textbox', { name: 'Neue Notiz' })
      await expect(newNoteInput).toBeFocused()
      await newNoteInput.fill('Roadmap')
      await page.getByRole('button', { name: 'Bestätigen' }).click()
      await expect(page.locator('.toast', { hasText: 'Notiz „Roadmap“ erstellt' })).toBeVisible()
      await expect(page).toHaveURL(/\/n\/n-/)
      await expect(page.locator('.title-input')).toHaveValue('Roadmap')
      const noteToastClose = page.locator('.toast', { hasText: 'Notiz „Roadmap“ erstellt' }).locator('.toast-close')
      if ((await noteToastClose.count()) > 0) await noteToastClose.click()

      // Zurück zur Wurzel über Navigation
      if (isMobile) {
        await page.locator('.menu-toggle').click()
        await page.locator('.rail-nav a', { hasText: 'NOTIZEN' }).click()
      } else {
        await page.locator('.rail-nav a', { hasText: 'NOTIZEN' }).click()
      }
      await expect(page).toHaveURL(/\/$/)

      // 3. Umbenennen (Notiz über ⋯-Knopf -> Umbenennen -> inline)
      await page.locator('.folder-note-item', { hasText: 'Roadmap' }).locator('.row-more').click()
      await expect(page.locator('.fs-menu')).toBeVisible()
      await page.locator('.fs-menu-item', { hasText: 'Umbenennen' }).click()
      const renameInput = page.getByRole('textbox', { name: 'Notiz umbenennen' })
      await expect(renameInput).toBeFocused()
      await renameInput.fill('Roadmap 2027')
      await page.getByRole('button', { name: 'Bestätigen' }).click()
      await expect(page.locator('.list')).toContainText('Roadmap 2027')
      expect(mock.renameNoteRequests.some((r) => r.title === 'Roadmap 2027')).toBe(true)
      const renameToastClose = page.locator('.toast', { hasText: 'Roadmap 2027' }).locator('.toast-close')
      if ((await renameToastClose.count()) > 0) await renameToastClose.click()

      // 4. Per Picker verschieben (Ordner Ideen nach Archiv, und prüfen dass eigener Unterbaum gesperrt ist)
      await page.locator('.folder-card-item', { hasText: 'Ideen' }).locator('.row-more').click()
      await page.locator('.fs-menu-item', { hasText: 'Verschieben nach…' }).click()
      await expect(page.locator('.fs-picker')).toBeVisible()
      await expect(page.locator('.fs-picker-row', { hasText: 'Ideen' })).toBeDisabled()
      await page.locator('.fs-picker-row', { hasText: 'Archiv' }).click()
      await page.locator('.fs-picker-footer .button.primary').click()
      await expect(page.locator('.cards.folders')).not.toContainText('Ideen')
      expect(mock.moveFolderRequests.some((m) => m.from === 'Ideen' && m.to === 'Archiv/Ideen')).toBe(true)
      const moveFolderToastClose = page.locator('.toast', { hasText: 'verschoben' }).locator('.toast-close')
      if ((await moveFolderToastClose.count()) > 0) await moveFolderToastClose.first().click()

      // 5. Mehrfachauswahl verschieben (in Projekte: Notiz 2 und Notiz 10 gemeinsam nach Inbox)
      await page.locator('.folder-card-item', { hasText: 'Projekte' }).locator('a').click()
      await expect(page).toHaveURL(/\/f\/Projekte$/)
      // Natürliche Sortierung prüfen: Notiz 2 vor Notiz 10
      await expect(page.locator('.folder-note-item')).toHaveCount(2)
      const noteTitles = await page.locator('.folder-note-item a strong').allTextContents()
      expect(noteTitles).toEqual(['Notiz 2', 'Notiz 10'])

      await page.locator('.folder-page').getByRole('button', { name: /Auswählen/i }).click()
      await expect(page.locator('.selection-bar')).toBeVisible()
      await page.locator('.folder-note-item', { hasText: 'Notiz 2' }).click()
      await page.locator('.folder-note-item', { hasText: 'Notiz 10' }).click()
      await expect(page.locator('.selection-count')).toContainText('2 ausgewählt')
      await page.locator('.selection-bar button', { hasText: 'Verschieben' }).click()
      await expect(page.locator('.fs-picker')).toBeVisible()
      await page.locator('.fs-picker-row', { hasText: 'Inbox' }).click()
      await page.locator('.fs-picker-footer .button.primary').click()
      expect(mock.moveNoteRequests.some((r) => r.ids.length === 2 && r.folder === 'Inbox')).toBe(true)
      await expect(page.locator('.list')).not.toContainText('Notiz 2')
      const moveNotesToastClose = page.locator('.toast', { hasText: 'verschoben' }).locator('.toast-close')
      if ((await moveNotesToastClose.count()) > 0) await moveNotesToastClose.first().click()

      // 6. Ordner mit Inhalt löschen (Projekte hat noch Unterordner Alpha mit Notiz Konzept) und per Undo zurückholen
      await page.locator('.crumbs a', { hasText: 'Alle Ordner' }).click()
      await page.locator('.folder-card-item', { hasText: 'Projekte' }).locator('.row-more').click()
      await page.locator('.fs-menu-item', { hasText: 'Löschen' }).click()
      const dialog = page.locator('[role="dialog"]')
      await expect(dialog).toBeVisible()
      await expect(dialog).toContainText('Landet im Papierkorb')
      await expect(dialog).toContainText('1 Notiz')
      await dialog.getByRole('button', { name: 'Löschen' }).click()
      await expect(page.locator('.cards.folders')).not.toContainText('Projekte')
      expect(mock.deleteFolderRequests.some((d) => d.path === 'Projekte' && d.recursive)).toBe(true)

      const undoToast = page.locator('.toast').last()
      await expect(undoToast).toContainText('Ordner „Projekte“ gelöscht')
      await undoToast.getByRole('button', { name: 'Rückgängig' }).click()
      await expect(page.locator('.cards.folders')).toContainText('Projekte')

      // Schnellwechsler am Handy über Lupe, am Desktop auch klickbar
      await page.getByRole('button', { name: 'Schnellwechsler öffnen' }).click()
      await expect(page.locator('.fs-quick')).toBeVisible()
      await page.locator('.fs-quick-head input').fill('Konzept')
      await expect(page.locator('.fs-quick-list')).toContainText('Konzept')
      await page.locator('.fs-quick-item', { hasText: 'Konzept' }).click()
      await expect(page).toHaveURL(/\/n\/n-alpha$/)
    })
  })
}

test('desktop shortcuts (Ctrl+P, F2, Delete, Ctrl+\\) and Drag & Drop', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createFsMock()
  await mock.install(page)
  await page.goto('/')

  // Inbox im Baum aufklappen
  await page.locator('.tree-row[data-tree-key="folder:Inbox"] .twisty').click()
  await expect(page.locator('.tree-row[data-tree-key="note:n-1"]')).toBeVisible()

  // Drag & Drop: Willkommen-Notiz auf Ordner Archiv ziehen
  const noteRow = page.locator('.tree-row[data-tree-key="note:n-1"]')
  const archivRow = page.locator('.tree-row[data-tree-key="folder:Archiv"]')
  await noteRow.dragTo(archivRow)
  expect(mock.moveNoteRequests.some((r) => r.ids.includes('n-1') && r.folder === 'Archiv')).toBe(true)
  await page.locator('.toast-close').first().click()

  // Archiv aufklappen, Notiz mit F2 umbenennen
  await page.locator('.tree-row[data-tree-key="folder:Archiv"] .twisty').click()
  const movedRow = page.locator('.tree-row[data-tree-key="note:n-1"]')
  await movedRow.focus()
  await page.keyboard.press('F2')
  const renameInput = page.getByRole('textbox', { name: 'Notiz umbenennen' })
  await expect(renameInput).toBeFocused()
  await renameInput.fill('Willkommen Neu')
  await renameInput.press('Enter')
  await expect(page.locator('.tree-row[data-tree-key="note:n-1"]')).toContainText('Willkommen Neu')
  await page.locator('.toast-close').first().click()

  // Entf löscht die fokussierte Notiz (mit Undo-Toast)
  await page.locator('.tree-row[data-tree-key="note:n-1"]').focus()
  await page.keyboard.press('Delete')
  await expect(page.locator('.toast').last()).toContainText('Notiz gelöscht')
  await expect(page.locator('.tree-row[data-tree-key="note:n-1"]')).toHaveCount(0)
  await page.locator('.toast').last().getByRole('button', { name: 'Rückgängig' }).click()
  await expect(page.locator('.tree-row[data-tree-key="note:n-1"]')).toBeVisible()

  // Strg+\ blendet Seitenleiste aus und wieder ein
  await page.keyboard.press('Control+\\')
  await expect(page.locator('.sidebar')).toBeHidden()
  await page.keyboard.press('Control+\\')
  await expect(page.locator('.sidebar')).toBeVisible()

  // Strg+P öffnet Schnellwechsler
  await page.keyboard.press('Control+p')
  await expect(page.locator('.fs-quick')).toBeVisible()
  await page.locator('.fs-quick-head input').fill('Notiz 2')
  await expect(page.locator('.fs-quick-list')).toContainText('Notiz 2')
  await expect(page.locator('.fs-quick-list')).not.toContainText('Willkommen')
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/n\/n-2$/)
})
