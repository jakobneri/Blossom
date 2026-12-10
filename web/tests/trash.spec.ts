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

function createTrashMock(now = Date.now()) {
  const notes = new Map<string, MockNote>([
    [
      'note-active',
      {
        id: 'note-active',
        path: 'Inbox/Projektplan.md',
        title: 'Projektplan',
        body_md: 'Aktive Notiz im Posteingang',
        tags: ['arbeit'],
        source: 'web',
        created_at: now - 3_600_000,
        updated_at: now - 600_000,
        version: 1,
        deleted_at: null,
        revisions: [
          {
            version: 1,
            ts: now - 3_600_000,
            deleted_at: null,
            path: 'Inbox/Projektplan.md',
            title: 'Projektplan',
            body_md: 'Aktive Notiz im Posteingang',
          },
        ],
      },
    ],
    [
      'note-del-old',
      {
        id: 'note-del-old',
        path: 'Archiv/Alte Notiz.md',
        title: 'Alte Notiz',
        body_md: 'Erster Entwurf',
        tags: [],
        source: 'web',
        created_at: now - 86_400_000 * 3,
        updated_at: now - 86_400_000 * 2,
        version: 3,
        deleted_at: now - 86_400_000 * 2,
        revisions: [
          {
            version: 1,
            ts: now - 86_400_000 * 3,
            deleted_at: null,
            path: 'Archiv/Alte Notiz.md',
            title: 'Alte Notiz',
            body_md: 'Alt',
          },
          {
            version: 2,
            ts: now - 86_400_000 * 2 - 10_000,
            deleted_at: null,
            path: 'Archiv/Alte Notiz.md',
            title: 'Alte Notiz',
            body_md: 'Zweite Fassung',
          },
          {
            version: 3,
            ts: now - 86_400_000 * 2,
            deleted_at: now - 86_400_000 * 2,
            path: 'Archiv/Alte Notiz.md',
            title: 'Alte Notiz',
            body_md: 'Zweite Fassung',
          },
        ],
      },
    ],
    [
      'note-del-new',
      {
        id: 'note-del-new',
        path: 'Inbox/Idee.md',
        title: 'Idee <img src=x onerror=alert(1)>',
        body_md: 'Frisch gelöscht',
        tags: ['idee'],
        source: 'web',
        created_at: now - 7_200_000,
        updated_at: now - 300_000,
        version: 2,
        deleted_at: now - 300_000,
        revisions: [
          {
            version: 1,
            ts: now - 7_200_000,
            deleted_at: null,
            path: 'Inbox/Idee.md',
            title: 'Idee <img src=x onerror=alert(1)>',
            body_md: 'Frisch gelöscht',
          },
          {
            version: 2,
            ts: now - 300_000,
            deleted_at: now - 300_000,
            path: 'Inbox/Idee.md',
            title: 'Idee <img src=x onerror=alert(1)>',
            body_md: 'Frisch gelöscht',
          },
        ],
      },
    ],
  ])

  let folderCalls = 0
  let notesListCalls = 0
  let conflictNextRestore = false
  let renameOnRestoreId: string | null = null
  const restoreRequests: { id: string; rev: number; version: string | null }[] = []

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
    const counts = new Map<string, number>()
    for (const n of active) {
      const idx = n.path.lastIndexOf('/')
      const folder = idx >= 0 ? n.path.slice(0, idx) : ''
      if (folder) counts.set(folder, (counts.get(folder) ?? 0) + 1)
    }
    const entries = [{ path: '', notes: 0, notes_total: active.length }]
    for (const [path, count] of counts.entries()) {
      entries.push({ path, notes: count, notes_total: count })
    }
    return entries
  }

  return {
    notes,
    restoreRequests,
    getFolderCalls: () => folderCalls,
    getNotesListCalls: () => notesListCalls,
    triggerConflictOnce: () => {
      conflictNextRestore = true
    },
    setRenameOnRestore: (id: string) => {
      renameOnRestoreId = id
    },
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
        if (path === '/api/v1/settings/schema') {
          return route.fulfill({ json: { sections: [], fields: [] } })
        }
        if (path === '/api/v1/graph') {
          return route.fulfill({ json: { nodes: [], edges: [], truncated: false, clusters: [] } })
        }
        if (path === '/api/v1/folders') {
          folderCalls += 1
          return route.fulfill({ json: buildFolders() })
        }
        if (path === '/api/v1/folders/list') {
          const folder = u.searchParams.get('path') ?? ''
          const active = [...notes.values()].filter((n) => n.deleted_at === null)
          const folderNotes = active.filter((n) => {
            const idx = n.path.lastIndexOf('/')
            const parent = idx >= 0 ? n.path.slice(0, idx) : ''
            return parent === folder
          })
          const subFolders = folder
            ? []
            : [...new Set(active.map((n) => n.path.split('/')[0]).filter(Boolean))].map((p) => ({
                path: p,
                notes: active.filter((n) => n.path.startsWith(`${p}/`)).length,
                notes_total: active.filter((n) => n.path.startsWith(`${p}/`)).length,
              }))
          return route.fulfill({
            json: { path: folder, folders: subFolders, notes: folderNotes.map(toSummary) },
          })
        }
        if (path === '/api/v1/notes' && req.method() === 'GET') {
          notesListCalls += 1
          const includeDeleted = u.searchParams.get('include_deleted') === 'true'
          const list = [...notes.values()].filter((n) => includeDeleted || n.deleted_at === null).map(toSummary)
          return route.fulfill({ json: list })
        }
        const noteMatch = path.match(/^\/api\/v1\/notes\/([^/]+)$/)
        if (noteMatch) {
          const id = decodeURIComponent(noteMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (req.method() === 'GET') return route.fulfill({ json: n })
          if (req.method() === 'DELETE') {
            const verParam = u.searchParams.get('version')
            if (verParam && Number(verParam) !== n.version) {
              return route.fulfill({ status: 409, json: { error: 'conflict', message: 'Version mismatch' } })
            }
            const ts = Date.now()
            n.deleted_at = ts
            n.updated_at = ts
            n.version += 1
            n.revisions.push({
              version: n.version,
              ts,
              deleted_at: ts,
              path: n.path,
              title: n.title,
              body_md: n.body_md,
            })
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
              snapshot: {
                ...n,
                version: r.version,
                deleted_at: r.deleted_at,
                path: r.path,
                title: r.title,
                body_md: r.body_md,
              },
            })),
          })
        }
        const restoreMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/revisions\/(\d+)\/restore$/)
        if (restoreMatch && req.method() === 'POST') {
          const id = decodeURIComponent(restoreMatch[1])
          const rev = Number(restoreMatch[2])
          const verParam = u.searchParams.get('version')
          restoreRequests.push({ id, rev, version: verParam })
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (conflictNextRestore || (verParam && Number(verParam) !== n.version)) {
            conflictNextRestore = false
            n.version += 1
            return route.fulfill({
              status: 409,
              json: { error: 'conflict', message: 'Version mismatch', current_version: n.version },
            })
          }
          const target = n.revisions.find((r) => r.version === rev)
          if (!target) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Revision not found' } })
          const ts = Date.now()
          n.deleted_at = target.deleted_at
          n.title = target.title
          n.body_md = target.body_md
          n.path = renameOnRestoreId === id ? target.path.replace(/\.md$/, ' (2).md') : target.path
          n.updated_at = ts
          n.version += 1
          n.revisions.push({
            version: n.version,
            ts,
            deleted_at: n.deleted_at,
            path: n.path,
            title: n.title,
            body_md: n.body_md,
          })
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

test('delete shows undo toast for 8s and undo restores note with version + 2', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createTrashMock()
  await mock.install(page)

  await page.goto('/n/note-active')
  await expect(page.locator('.title-input')).toHaveValue('Projektplan', { timeout: 15_000 })
  await expect(page.locator('.meta-row')).toContainText('v1')

  const foldersBeforeDelete = mock.getFolderCalls()
  await page.getByRole('button', { name: 'Aktionen für Notiz' }).click()
  await page.getByRole('menuitem', { name: 'Löschen' }).click()

  await expect(page).toHaveURL(/\/f\/Inbox$/)
  const toast = page.locator('.toast')
  await expect(toast).toBeVisible()
  await expect(toast).toContainText('Notiz gelöscht')
  await expect(toast.getByRole('button', { name: 'Rückgängig' })).toBeVisible()
  await expect.poll(() => mock.getFolderCalls()).toBeGreaterThan(foldersBeforeDelete)
  await expect(page.locator('.list')).not.toContainText('Projektplan')

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/undo-toast-1280x800.png` })
  }

  const foldersBeforeUndo = mock.getFolderCalls()
  await toast.getByRole('button', { name: 'Rückgängig' }).click()

  await expect.poll(() => mock.restoreRequests.length).toBe(1)
  expect(mock.restoreRequests[0]).toEqual({ id: 'note-active', rev: 1, version: '2' })
  expect(mock.notes.get('note-active')?.version).toBe(3)
  expect(mock.notes.get('note-active')?.deleted_at).toBeNull()
  await expect.poll(() => mock.getFolderCalls()).toBeGreaterThan(foldersBeforeUndo)
  await expect(page.locator('.list')).toContainText('Projektplan')

  await page.locator('.list a', { hasText: 'Projektplan' }).click()
  await expect(page.locator('.meta-row')).toContainText('v3')
})

test('undo toast fits 390px mobile without overflow', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const mock = createTrashMock()
  await mock.install(page)

  await page.goto('/n/note-active')
  await expect(page.locator('.title-input')).toHaveValue('Projektplan', { timeout: 15_000 })
  await page.getByRole('button', { name: 'Aktionen für Notiz' }).click()
  await page.getByRole('menuitem', { name: 'Löschen' }).click()

  const toast = page.locator('.toast', { hasText: 'Notiz gelöscht' })
  await expect(toast).toBeVisible()
  const noOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  expect(noOverflow).toBe(true)

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/undo-toast-390x800.png` })
  }
})

test('undo toast auto-dismisses after 8 seconds', async ({ page }) => {
  await page.clock.install()
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createTrashMock()
  await mock.install(page)

  await page.goto('/n/note-active')
  await expect(page.locator('.title-input')).toHaveValue('Projektplan', { timeout: 15_000 })
  await page.getByRole('button', { name: 'Aktionen für Notiz' }).click()
  await page.getByRole('menuitem', { name: 'Löschen' }).click()

  const toast = page.locator('.toast', { hasText: 'Notiz gelöscht' })
  await expect(toast).toBeVisible()
  await page.clock.runFor(7500)
  await expect(toast).toBeVisible()
  await page.clock.runFor(600)
  await expect(toast).toBeHidden()
})

for (const vp of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'mobile', width: 390, height: 800 },
]) {
  test(`trash view lists deleted notes sorted newest first, restores, and fits ${vp.name}`, async ({ page }) => {
    await page.setViewportSize({ width: vp.width, height: vp.height })
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))

    const mock = createTrashMock()
    mock.setRenameOnRestore('note-del-new')
    await mock.install(page)

    await page.goto('/')
    if (vp.width <= 860) {
      await page.getByRole('button', { name: 'Menü' }).click()
    }
    const trashLink = page.locator('.sidebar-footer a', { hasText: 'Papierkorb' })
    await expect(trashLink).toBeVisible()
    await trashLink.click()

    await expect(page).toHaveURL(/\/trash$/)
    const items = page.locator('.trash-item')
    await expect(items).toHaveCount(2)
    await expect(items.nth(0)).toContainText('Idee <img src=x onerror=alert(1)>')
    await expect(items.nth(0)).toContainText('Inbox/Idee.md')
    await expect(items.nth(0)).toContainText('gelöscht vor')
    await expect(items.nth(1)).toContainText('Alte Notiz')
    await expect(items.nth(1)).toContainText('Archiv/Alte Notiz.md')
    await expect(page.locator('.trash-list')).not.toContainText('Projektplan')
    await expect(page.locator('.trash-list img')).toHaveCount(0)
    await expect(page.getByRole('button', { name: /endgültig/i })).toHaveCount(0)

    const noOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
    expect(noOverflow).toBe(true)

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/trash-${vp.width}x${vp.height}.png` })
    }

    const foldersBefore = mock.getFolderCalls()
    await items.nth(0).getByRole('button', { name: 'Wiederherstellen' }).click()

    await expect(items).toHaveCount(1)
    await expect.poll(() => mock.getFolderCalls()).toBeGreaterThan(foldersBefore)
    await expect(page.locator('.trash-notice')).toContainText('Inbox/Idee (2).md')
    expect(mock.restoreRequests[0]).toEqual({ id: 'note-del-new', rev: 1, version: '2' })

    // Zweite gelöschte Notiz muss neueste nicht-gelöschte Revision (v2, nicht v1) wählen.
    await items.nth(0).getByRole('button', { name: 'Wiederherstellen' }).click()
    await expect(page.locator('.empty')).toContainText('Der Papierkorb ist leer.')
    expect(mock.restoreRequests[1]).toEqual({ id: 'note-del-old', rev: 2, version: '3' })

    expect(errors).toEqual([])
  })
}

test('trash view handles 409 conflict by reloading list and showing message', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createTrashMock()
  mock.triggerConflictOnce()
  await mock.install(page)

  await page.goto('/trash')
  await expect(page.locator('.trash-item')).toHaveCount(2)
  const listCallsBefore = mock.getNotesListCalls()

  await page.locator('.trash-item').first().getByRole('button', { name: 'Wiederherstellen' }).click()

  await expect(page.getByRole('alert')).toContainText('Konflikt')
  await expect.poll(() => mock.getNotesListCalls()).toBeGreaterThan(listCallsBefore)
  await expect(page.locator('.trash-item')).toHaveCount(2)
})

test('android embed mode does not expose /trash', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const mock = createTrashMock()
  await mock.install(page)
  await page.addInitScript(() => {
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-bearer-token',
      open: () => {},
      expired: () => {},
    }
  })

  await page.goto('/trash')
  await expect(page.locator('.embedded')).toBeVisible()
  await expect(page.locator('.trash-page')).toHaveCount(0)
  await expect(page.locator('.sidebar')).toHaveCount(0)
  await expect(page.getByText('Papierkorb')).toHaveCount(0)
})
