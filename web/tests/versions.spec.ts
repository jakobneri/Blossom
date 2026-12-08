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

interface MockKnowledge {
  id: string
  kind: 'fact' | 'preference' | 'reference' | 'summary'
  content: string
  scope: string | null
  source_ref: string | null
  confidence: number | null
  created_by: string | null
  created_at: number
  updated_at: number
  deleted_at: number | null
  version: number
  revisions: {
    version: number
    ts: number
    client_id: string | null
    snapshot: {
      kind: 'fact' | 'preference' | 'reference' | 'summary'
      content: string
      scope: string | null
      source_ref: string | null
      deleted_at: number | null
    }
  }[]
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
  revisions: {
    version: number
    ts: number
    client_id: string | null
    deleted_at: number | null
    path: string
    title: string
    tags?: string[]
    body_md: string
  }[]
}

function createVersionsMock(now = Date.now()) {
  const clients = [
    {
      id: 'client-claude',
      name: 'claude-code',
      kind: 'agent' as const,
      scopes: ['knowledge:read', 'knowledge:write'],
      created_at: now - 86_400_000,
      last_seen: now - 60_000,
    },
    {
      id: 'client-pixel',
      name: 'Pixel 9',
      kind: 'android' as const,
      scopes: ['knowledge:read'],
      created_at: now - 86_400_000,
      last_seen: now - 120_000,
    },
  ]

  const knowledge = new Map<string, MockKnowledge>([
    [
      'k-1',
      {
        id: 'k-1',
        kind: 'fact',
        content: 'Aktueller Stand <script>alert(1)</script>',
        scope: 'blossom',
        source_ref: 'docs/spec.md',
        confidence: 0.95,
        created_by: 'client-claude',
        created_at: now - 3_600_000,
        updated_at: now - 300_000,
        deleted_at: null,
        version: 3,
        revisions: [
          {
            version: 1,
            ts: now - 3_600_000,
            client_id: 'client-claude',
            snapshot: {
              kind: 'fact',
              content: 'Erste Fassung',
              scope: 'blossom',
              source_ref: 'docs/spec.md',
              deleted_at: null,
            },
          },
          {
            version: 2,
            ts: now - 1_800_000,
            client_id: 'client-missing',
            snapshot: {
              kind: 'preference',
              content: 'Zweite Fassung <img src=x onerror=alert(1)>',
              scope: 'ui',
              source_ref: null,
              deleted_at: null,
            },
          },
          {
            version: 3,
            ts: now - 300_000,
            client_id: null,
            snapshot: {
              kind: 'fact',
              content: 'Aktueller Stand <script>alert(1)</script>',
              scope: 'blossom',
              source_ref: 'docs/spec.md',
              deleted_at: null,
            },
          },
        ],
      },
    ],
    [
      'k-del',
      {
        id: 'k-del',
        kind: 'reference',
        content: 'Neuester aktiver Stand',
        scope: 'ops',
        source_ref: null,
        confidence: 0.8,
        created_by: 'client-pixel',
        created_at: now - 7_200_000,
        updated_at: now - 600_000,
        deleted_at: now - 600_000,
        version: 3,
        revisions: [
          {
            version: 1,
            ts: now - 7_200_000,
            client_id: 'client-pixel',
            snapshot: {
              kind: 'reference',
              content: 'Alter Stand',
              scope: 'ops',
              source_ref: null,
              deleted_at: null,
            },
          },
          {
            version: 2,
            ts: now - 3_600_000,
            client_id: 'client-claude',
            snapshot: {
              kind: 'reference',
              content: 'Neuester aktiver Stand',
              scope: 'ops',
              source_ref: null,
              deleted_at: null,
            },
          },
          {
            version: 3,
            ts: now - 600_000,
            client_id: 'client-pixel',
            snapshot: {
              kind: 'reference',
              content: 'Neuester aktiver Stand',
              scope: 'ops',
              source_ref: null,
              deleted_at: now - 600_000,
            },
          },
        ],
      },
    ],
    [
      'k-diff',
      {
        id: 'k-diff',
        kind: 'fact',
        content: [
          'Überschrift: Blossom Sync',
          'Zeile 1 unverändert',
          'Zeile 2 unverändert',
          'Zeile 3 unverändert',
          'Zeile 4 unverändert',
          'Zeile 5 unverändert',
          'Alt: Sync läuft alle 60 Sekunden',
          'Schlusszeile <script>alert("k")</script>',
        ].join('\n'),
        scope: 'sync-v2',
        source_ref: 'docs/sync.md',
        confidence: 0.9,
        created_by: 'client-claude',
        created_at: now - 5_000_000,
        updated_at: now - 400_000,
        deleted_at: null,
        version: 2,
        revisions: [
          {
            version: 1,
            ts: now - 5_000_000,
            client_id: 'client-claude',
            snapshot: {
              kind: 'reference',
              content: [
                'Überschrift: Blossom Sync',
                'Zeile 1 unverändert',
                'Zeile 2 unverändert',
                'Zeile 3 unverändert',
                'Zeile 4 unverändert',
                'Zeile 5 unverändert',
                'Alt: Sync läuft manuell',
                'Schlusszeile',
              ].join('\n'),
              scope: 'sync-v1',
              source_ref: 'docs/sync.md',
              deleted_at: null,
            },
          },
          {
            version: 2,
            ts: now - 400_000,
            client_id: 'client-claude',
            snapshot: {
              kind: 'fact',
              content: [
                'Überschrift: Blossom Sync',
                'Zeile 1 unverändert',
                'Zeile 2 unverändert',
                'Zeile 3 unverändert',
                'Zeile 4 unverändert',
                'Zeile 5 unverändert',
                'Alt: Sync läuft alle 60 Sekunden',
                'Schlusszeile <script>alert("k")</script>',
              ].join('\n'),
              scope: 'sync-v2',
              source_ref: 'docs/sync.md',
              deleted_at: null,
            },
          },
        ],
      },
    ],
  ])

  const noteDiffV1Body = [
    'Einleitung Zeile 1',
    'Einleitung Zeile 2',
    'Alter Absatz zum Entfernen',
    'Kontextblock Zeile 1',
    'Kontextblock Zeile 2',
    'Kontextblock Zeile 3',
    'Kontextblock Zeile 4',
    'Kontextblock Zeile 5',
    'Kontextblock Zeile 6',
    'Kontextblock Zeile 7',
    'Kontextblock Zeile 8',
    'Abschluss A',
    'Abschluss B',
    'Abschluss C',
    'Abschluss D',
  ].join('\n')

  const noteDiffV2Body = [
    'Einleitung Zeile 1',
    'Einleitung Zeile 2',
    'Neuer Absatz mit <script>alert("xss")</script> und langem Link https://example.com/' + 'a'.repeat(90),
    'Kontextblock Zeile 1',
    'Kontextblock Zeile 2',
    'Kontextblock Zeile 3',
    'Kontextblock Zeile 4',
    'Kontextblock Zeile 5',
    'Kontextblock Zeile 6',
    'Kontextblock Zeile 7',
    'Kontextblock Zeile 8',
    'Eingefügte Zwischenzeile',
    'Abschluss A',
    'Abschluss B',
    'Abschluss C',
    'Abschluss D',
  ].join('\n')

  const noteDiffV3Body = [
    'Einleitung Zeile 1 (überarbeitet)',
    'Einleitung Zeile 2',
    'Neuer Absatz mit <script>alert("xss")</script> und langem Link https://example.com/' + 'a'.repeat(90),
    'Kontextblock Zeile 1',
    'Kontextblock Zeile 2',
    'Kontextblock Zeile 3',
    'Kontextblock Zeile 4',
    'Kontextblock Zeile 5',
    'Kontextblock Zeile 6',
    'Kontextblock Zeile 7',
    'Kontextblock Zeile 8',
    'Eingefügte Zwischenzeile',
    'Abschluss A',
    'Abschluss B',
    'Abschluss C',
    'Abschluss D <img src=x onerror=alert(2)>',
  ].join('\n')

  const notes = new Map<string, MockNote>([
    [
      'note-diff',
      {
        id: 'note-diff',
        path: 'Projekte/Projektplan.md',
        title: 'Projektplan Final',
        body_md: noteDiffV3Body,
        tags: ['aktiv'],
        source: 'web',
        created_at: now - 7_200_000,
        updated_at: now - 200_000,
        version: 3,
        deleted_at: null,
        revisions: [
          {
            version: 1,
            ts: now - 7_200_000,
            client_id: 'client-claude',
            deleted_at: null,
            path: 'Inbox/Projektplan.md',
            title: 'Projektplan Entwurf',
            tags: ['entwurf'],
            body_md: noteDiffV1Body,
          },
          {
            version: 2,
            ts: now - 3_600_000,
            client_id: 'client-pixel',
            deleted_at: null,
            path: 'Projekte/Projektplan.md',
            title: 'Projektplan v2',
            tags: ['entwurf', 'aktiv'],
            body_md: noteDiffV2Body,
          },
          {
            version: 3,
            ts: now - 200_000,
            client_id: null,
            deleted_at: null,
            path: 'Projekte/Projektplan.md',
            title: 'Projektplan Final',
            tags: ['aktiv'],
            body_md: noteDiffV3Body,
          },
        ],
      },
    ],
    [
      'note-1',
      {
        id: 'note-1',
        path: 'Notizen/Architektur.md',
        title: 'Aktueller Titel',
        body_md: 'Aktueller Text',
        tags: ['arch'],
        source: 'web',
        created_at: now - 3_600_000,
        updated_at: now - 600_000,
        version: 2,
        deleted_at: null,
        revisions: [
          {
            version: 1,
            ts: now - 3_600_000,
            client_id: 'client-claude',
            deleted_at: null,
            path: 'Notizen/Architektur.md',
            title: 'Erster Titel',
            body_md: 'Erster Body <img src=x onerror=alert(1)>',
          },
          {
            version: 2,
            ts: now - 600_000,
            client_id: null,
            deleted_at: null,
            path: 'Notizen/Architektur.md',
            title: 'Aktueller Titel',
            body_md: 'Aktueller Text',
          },
        ],
      },
    ],
  ])

  let knowledgeListCalls = 0
  let knowledgeRevCalls = 0
  let noteGetCalls = 0
  let conflictKnowledgeContent: string | null = null
  let conflictNoteTitle: string | null = null
  const knowledgeRestores: { id: string; rev: number; version: string | null }[] = []
  const noteRestores: { id: string; rev: number; version: string | null }[] = []

  return {
    knowledge,
    notes,
    knowledgeRestores,
    noteRestores,
    getKnowledgeListCalls: () => knowledgeListCalls,
    getKnowledgeRevCalls: () => knowledgeRevCalls,
    getNoteGetCalls: () => noteGetCalls,
    triggerKnowledgeConflictOnce: (remoteContent: string) => {
      conflictKnowledgeContent = remoteContent
    },
    triggerNoteConflictOnce: (remoteTitle: string) => {
      conflictNoteTitle = remoteTitle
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
        if (path === '/api/v1/clients') {
          return route.fulfill({ json: clients })
        }
        if (path === '/api/v1/folders') {
          return route.fulfill({ json: [{ path: 'Notizen', notes: 1, notes_total: 1 }] })
        }
        if (path === '/api/v1/knowledge' && req.method() === 'GET') {
          knowledgeListCalls += 1
          const includeDeleted = u.searchParams.get('include_deleted') === 'true'
          const list = [...knowledge.values()]
            .filter((k) => includeDeleted || k.deleted_at === null)
            .map(({ revisions: _r, ...rest }) => rest)
          return route.fulfill({ json: list })
        }
        const kRevMatch = path.match(/^\/api\/v1\/knowledge\/([^/]+)\/revisions$/)
        if (kRevMatch && req.method() === 'GET') {
          knowledgeRevCalls += 1
          const id = decodeURIComponent(kRevMatch[1])
          const k = knowledge.get(id)
          if (!k) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          const { revisions: _r, ...base } = k
          return route.fulfill({
            json: k.revisions.map((r) => ({
              version: r.version,
              ts: r.ts,
              client_id: r.client_id,
              snapshot: {
                ...base,
                version: r.version,
                kind: r.snapshot.kind,
                content: r.snapshot.content,
                scope: r.snapshot.scope,
                source_ref: r.snapshot.source_ref,
                deleted_at: r.snapshot.deleted_at,
              },
            })),
          })
        }
        const kRestoreMatch = path.match(/^\/api\/v1\/knowledge\/([^/]+)\/revisions\/(\d+)\/restore$/)
        if (kRestoreMatch && req.method() === 'POST') {
          const id = decodeURIComponent(kRestoreMatch[1])
          const rev = Number(kRestoreMatch[2])
          const verParam = u.searchParams.get('version')
          knowledgeRestores.push({ id, rev, version: verParam })
          const k = knowledge.get(id)
          if (!k) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (conflictKnowledgeContent !== null || (verParam && Number(verParam) !== k.version)) {
            const remote = conflictKnowledgeContent ?? k.content
            conflictKnowledgeContent = null
            const ts = Date.now()
            k.version += 1
            k.content = remote
            k.updated_at = ts
            k.revisions.push({
              version: k.version,
              ts,
              client_id: 'client-claude',
              snapshot: {
                kind: k.kind,
                content: k.content,
                scope: k.scope,
                source_ref: k.source_ref,
                deleted_at: k.deleted_at,
              },
            })
            return route.fulfill({
              status: 409,
              json: { error: 'conflict', message: 'Version mismatch', current_version: k.version },
            })
          }
          const target = k.revisions.find((r) => r.version === rev)
          if (!target) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Revision not found' } })
          const ts = Date.now()
          k.kind = target.snapshot.kind
          k.content = target.snapshot.content
          k.scope = target.snapshot.scope
          k.source_ref = target.snapshot.source_ref
          k.deleted_at = target.snapshot.deleted_at
          k.updated_at = ts
          k.version += 1
          k.revisions.push({
            version: k.version,
            ts,
            client_id: null,
            snapshot: {
              kind: k.kind,
              content: k.content,
              scope: k.scope,
              source_ref: k.source_ref,
              deleted_at: k.deleted_at,
            },
          })
          const { revisions: _r, ...rest } = k
          return route.fulfill({ json: rest })
        }
        const noteMatch = path.match(/^\/api\/v1\/notes\/([^/]+)$/)
        if (noteMatch && req.method() === 'GET') {
          noteGetCalls += 1
          const id = decodeURIComponent(noteMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          const { revisions: _r, ...rest } = n
          return route.fulfill({ json: rest })
        }
        const noteRevMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/revisions$/)
        if (noteRevMatch && req.method() === 'GET') {
          const id = decodeURIComponent(noteRevMatch[1])
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          const { revisions: _r, ...base } = n
          return route.fulfill({
            json: n.revisions.map((r) => ({
              version: r.version,
              ts: r.ts,
              client_id: r.client_id,
              snapshot: {
                ...base,
                version: r.version,
                deleted_at: r.deleted_at,
                path: r.path,
                title: r.title,
                tags: r.tags ?? base.tags,
                body_md: r.body_md,
              },
            })),
          })
        }
        const noteRestoreMatch = path.match(/^\/api\/v1\/notes\/([^/]+)\/revisions\/(\d+)\/restore$/)
        if (noteRestoreMatch && req.method() === 'POST') {
          const id = decodeURIComponent(noteRestoreMatch[1])
          const rev = Number(noteRestoreMatch[2])
          const verParam = u.searchParams.get('version')
          noteRestores.push({ id, rev, version: verParam })
          const n = notes.get(id)
          if (!n) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Not found' } })
          if (conflictNoteTitle !== null || (verParam && Number(verParam) !== n.version)) {
            const remoteTitle = conflictNoteTitle ?? n.title
            conflictNoteTitle = null
            const ts = Date.now()
            n.version += 1
            n.title = remoteTitle
            n.updated_at = ts
            n.revisions.push({
              version: n.version,
              ts,
              client_id: null,
              deleted_at: n.deleted_at,
              path: n.path,
              title: n.title,
              body_md: n.body_md,
            })
            return route.fulfill({
              status: 409,
              json: { error: 'conflict', message: 'Version mismatch', current_version: n.version },
            })
          }
          const target = n.revisions.find((r) => r.version === rev)
          if (!target) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'Revision not found' } })
          const ts = Date.now()
          n.deleted_at = target.deleted_at
          n.path = target.path
          n.title = target.title
          n.body_md = target.body_md
          n.updated_at = ts
          n.version += 1
          n.revisions.push({
            version: n.version,
            ts,
            client_id: null,
            deleted_at: n.deleted_at,
            path: n.path,
            title: n.title,
            body_md: n.body_md,
          })
          const { revisions: _r, ...rest } = n
          return route.fulfill({ json: rest })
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

test('knowledge versions list shows clients, expands safely, restores older version and deleted entries', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  const mock = createVersionsMock()
  await mock.install(page)

  await page.goto('/knowledge')
  const card = page.locator('#k-k-1')
  await expect(card).toBeVisible({ timeout: 15_000 })
  await expect(card).toContainText('Aktueller Stand <script>alert(1)</script>')
  await expect(card).toContainText('v3')

  // Versionen aufklappen: Reihenfolge, Zeitstempel, Client-Mapping und "unbekannt"
  await card.getByRole('button', { name: 'Versionen' }).click()
  const rows = card.locator('.versions > li')
  await expect(rows).toHaveCount(3)

  await expect(rows.nth(0)).toContainText('v3')
  await expect(rows.nth(0)).toContainText('unbekannt')
  await expect(rows.nth(0).getByRole('button', { name: 'Wiederherstellen' })).toHaveCount(0)

  await expect(rows.nth(1)).toContainText('v2')
  await expect(rows.nth(1)).toContainText('unbekannt')
  await expect(rows.nth(1).getByRole('button', { name: 'Wiederherstellen' })).toBeVisible()

  await expect(rows.nth(2)).toContainText('v1')
  await expect(rows.nth(2)).toContainText('claude-code')
  await expect(rows.nth(2).getByRole('button', { name: 'Wiederherstellen' })).toBeVisible()

  // Zeitstempel-Format (de-DE date + HH:MM)
  await expect(rows.nth(2).locator('.version-toggle')).toContainText(/\d{2}\.\d{2}\.\d{4}.*\d{2}:\d{2}/)

  // Vorschau aufklappen: Inhalt wird als Text gerendert (kein HTML)
  await rows.nth(1).locator('.version-toggle').click()
  const preview = rows.nth(1).locator('.preview')
  await expect(preview).toBeVisible()
  await expect(preview).toContainText('Zweite Fassung <img src=x onerror=alert(1)>')
  await expect(card.locator('img')).toHaveCount(0)
  await expect(card.locator('script')).toHaveCount(0)

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/knowledge-versions-1280x800.png` })
  }

  // Ältere Revision (v1) mit Bestätigung wiederherstellen -> Content aktualisiert, Version +1
  page.once('dialog', async (dialog) => {
    expect(dialog.type()).toBe('confirm')
    expect(dialog.message()).toContain('Version 1')
    await dialog.accept()
  })
  await rows.nth(2).getByRole('button', { name: 'Wiederherstellen' }).click()

  await expect.poll(() => mock.knowledgeRestores.length).toBe(1)
  expect(mock.knowledgeRestores[0]).toEqual({ id: 'k-1', rev: 1, version: '3' })
  await expect(card.locator('.k-content')).toHaveText('Erste Fassung')
  await expect(card.locator('.k-meta').first()).toContainText('v4')
  await expect(card.locator('.versions > li')).toHaveCount(4)
  await expect(card.locator('.versions > li').first()).toContainText('v4')
  await expect(card.locator('.versions > li').first().getByRole('button', { name: 'Wiederherstellen' })).toHaveCount(0)

  // Gelöschtes Wissen unter „Gelöschte zeigen“ wiederherstellen -> wählt neueste aktive Revision (v2)
  await page.getByLabel('Gelöschte zeigen').check()
  const deletedCard = page.locator('#k-k-del')
  await expect(deletedCard).toBeVisible()
  await expect(deletedCard).toContainText('gelöscht')

  await deletedCard.getByRole('button', { name: 'Wiederherstellen' }).click()
  await expect.poll(() => mock.knowledgeRestores.length).toBe(2)
  expect(mock.knowledgeRestores[1]).toEqual({ id: 'k-del', rev: 2, version: '3' })
  await expect(deletedCard).not.toHaveClass(/\bdeleted\b/)
  await expect(deletedCard.locator('.k-meta').first()).toContainText('v4')
  await expect(deletedCard.getByRole('button', { name: 'Bearbeiten' })).toBeVisible()

  // Zurück zur normalen Liste (ohne „Gelöschte zeigen“): wiederhergestellter Eintrag erscheint dort
  await page.getByLabel('Gelöschte zeigen').uncheck()
  await expect(page.locator('#k-k-del')).toBeVisible()
  await expect(page.locator('#k-k-del .k-content')).toHaveText('Neuester aktiver Stand')

  expect(errors).toEqual([])
})

test('knowledge version restore handles 409 conflict by reloading and showing alert banner', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createVersionsMock()
  mock.triggerKnowledgeConflictOnce('Geänderter Stand vom Agenten')
  await mock.install(page)

  await page.goto('/knowledge')
  const card = page.locator('#k-k-1')
  await expect(card).toBeVisible({ timeout: 15_000 })

  await card.getByRole('button', { name: 'Versionen' }).click()
  await expect(card.locator('.versions > li')).toHaveCount(3)

  const listBefore = mock.getKnowledgeListCalls()
  const revsBefore = mock.getKnowledgeRevCalls()

  page.once('dialog', (dialog) => dialog.accept())
  await card.locator('.versions > li').nth(2).getByRole('button', { name: 'Wiederherstellen' }).click()

  await expect(card.getByRole('alert')).toContainText('Konflikt')
  await expect.poll(() => mock.getKnowledgeListCalls()).toBeGreaterThan(listBefore)
  await expect.poll(() => mock.getKnowledgeRevCalls()).toBeGreaterThan(revsBefore)
  await expect(card.locator('.k-content')).toHaveText('Geänderter Stand vom Agenten')
  await expect(card.locator('.k-meta').first()).toContainText('v4')
  await expect(card.locator('.versions > li')).toHaveCount(4)
})

test('note revisions use shared Versions component and handle 409 conflict', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  const mock = createVersionsMock()
  mock.triggerNoteConflictOnce('Konflikt-Titel v3')
  await mock.install(page)

  await page.goto('/n/note-1')
  await expect(page.locator('.title-input')).toHaveValue('Aktueller Titel', { timeout: 15_000 })

  await page.locator('.details .tabs button', { hasText: 'Versionen' }).click()
  const rows = page.locator('.details .versions > li')
  await expect(rows).toHaveCount(2)
  await expect(rows.nth(0)).toContainText('v2')
  await expect(rows.nth(0).getByRole('button', { name: 'Wiederherstellen' })).toHaveCount(0)
  await expect(rows.nth(1)).toContainText('v1')
  await expect(rows.nth(1).getByRole('button', { name: 'Wiederherstellen' })).toBeVisible()

  await rows.nth(1).locator('.version-toggle').click()
  await expect(rows.nth(1).locator('.preview')).toContainText('Erster Titel')
  await expect(rows.nth(1).locator('.preview')).toContainText('Erster Body <img src=x onerror=alert(1)>')
  await expect(page.locator('.details img')).toHaveCount(0)

  // 409 bei Wiederherstellen -> Notiz & Revisionen neu laden, Konflikt-Banner anzeigen
  const noteGetsBefore = mock.getNoteGetCalls()
  page.once('dialog', (dialog) => dialog.accept())
  await rows.nth(1).getByRole('button', { name: 'Wiederherstellen' }).click()

  await expect.poll(() => mock.getNoteGetCalls()).toBeGreaterThan(noteGetsBefore)
  await expect(page.locator('.title-input')).toHaveValue('Konflikt-Titel v3')
  await expect(page.locator('.meta-row')).toContainText('v3')
  await expect(page.locator('.details').getByRole('alert')).toContainText('Konflikt')
  await expect(page.locator('.details .versions > li')).toHaveCount(3)

  // Zweiter Versuch mit aktueller Version (v3) stellt v1 wieder her -> v4
  page.once('dialog', (dialog) => dialog.accept())
  await page.locator('.details .versions > li').last().getByRole('button', { name: 'Wiederherstellen' }).click()

  await expect.poll(() => mock.noteRestores.length).toBe(2)
  expect(mock.noteRestores[1]).toEqual({ id: 'note-1', rev: 1, version: '3' })
  await expect(page.locator('.title-input')).toHaveValue('Erster Titel')
  await expect(page.locator('.meta-row')).toContainText('v4')
  expect(errors).toEqual([])
})

test('knowledge versions and note versions fit 390px mobile without horizontal overflow', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  const mock = createVersionsMock()
  await mock.install(page)

  await page.goto('/knowledge')
  await expect(page.locator('#k-k-1')).toBeVisible({ timeout: 15_000 })
  await page.getByLabel('Gelöschte zeigen').check()
  await expect(page.locator('#k-k-del')).toBeVisible()

  await page.locator('#k-k-1').getByRole('button', { name: 'Versionen' }).click()
  await page.locator('#k-k-1 .versions > li').nth(1).locator('.version-toggle').click()
  await expect(page.locator('#k-k-1 .preview')).toBeVisible()

  const knowledgeNoOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  expect(knowledgeNoOverflow).toBe(true)

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/knowledge-versions-390x800.png` })
  }

  await page.goto('/n/note-1')
  await expect(page.locator('.title-input')).toHaveValue('Aktueller Titel', { timeout: 15_000 })
  await page.locator('.details .tabs button', { hasText: 'Versionen' }).click()
  await page.locator('.details .versions > li').nth(1).locator('.version-toggle').click()
  await expect(page.locator('.details .preview')).toBeVisible()

  const noteNoOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  expect(noteNoOverflow).toBe(true)

  expect(errors).toEqual([])
})

test('note versions show line + metadata diff, collapse >3 unchanged lines, toggle fulltext, and render safely', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  const mock = createVersionsMock()
  await mock.install(page)

  await page.goto('/n/note-diff')
  await expect(page.locator('.title-input')).toHaveValue('Projektplan Final', { timeout: 15_000 })

  await page.locator('.details .tabs button', { hasText: 'Versionen' }).click()
  const rows = page.locator('.details .versions > li')
  await expect(rows).toHaveCount(3)

  // v2 gegen v1 aufklappen: Standardansicht ist „Änderungen“
  await rows.nth(1).locator('.version-toggle').click()
  const preview = rows.nth(1).locator('.preview')
  await expect(preview).toBeVisible()

  const diffTab = preview.getByRole('tab', { name: 'Änderungen' })
  const fullTab = preview.getByRole('tab', { name: 'Volltext' })
  await expect(diffTab).toHaveAttribute('aria-selected', 'true')
  await expect(fullTab).toHaveAttribute('aria-selected', 'false')

  // Metadaten-Diff am Kopf des Diffs
  const metaGroup = preview.locator('.diff-meta-group')
  await expect(metaGroup).toContainText('−Titel: Projektplan Entwurf')
  await expect(metaGroup).toContainText('+Titel: Projektplan v2')
  await expect(metaGroup).toContainText('−Pfad: Inbox/Projektplan.md')
  await expect(metaGroup).toContainText('+Pfad: Projekte/Projektplan.md')
  await expect(metaGroup).toContainText('−Tags: #entwurf')
  await expect(metaGroup).toContainText('+Tags: #entwurf, #aktiv')

  // Entfernte und hinzugefügte Zeilen mit Präfix und Klassen
  const removed = preview.locator('.diff-view > .diff-line-remove')
  const added = preview.locator('.diff-view > .diff-line-add')
  await expect(removed.first()).toContainText('−Alter Absatz zum Entfernen')
  await expect(added.first()).toContainText('+Neuer Absatz mit <script>alert("xss")</script>')
  await expect(added.nth(1)).toContainText('+Eingefügte Zwischenzeile')

  // <= 3 unveränderte Zeilen bleiben sichtbar (Einleitung Zeile 1 & 2)
  await expect(preview.locator('.diff-view > .diff-line-equal', { hasText: 'Einleitung Zeile 1' })).toBeVisible()
  await expect(preview.locator('.diff-view > .diff-line-equal', { hasText: 'Einleitung Zeile 2' })).toBeVisible()

  // > 3 unveränderte Zeilen sind eingeklappt (8er-Block und 4er-Block)
  const collapse8 = preview.getByRole('button', { name: '… 8 unveränderte Zeilen' })
  const collapse4 = preview.getByRole('button', { name: '… 4 unveränderte Zeilen' })
  await expect(collapse8).toBeVisible()
  await expect(collapse4).toBeVisible()
  await expect(preview.locator('.diff-view')).not.toContainText('Kontextblock Zeile 4')

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/note-diff-1280x800.png` })
  }

  // Eingeklappten 8er-Block aufklappen -> Zeilen erscheinen an Ort und Stelle
  await collapse8.click()
  await expect(collapse8).toHaveCount(0)
  await expect(preview.locator('.diff-view > .diff-line-equal', { hasText: 'Kontextblock Zeile 4' })).toBeVisible()
  await expect(collapse4).toBeVisible()

  // XSS-Sicherheit: keine echten Script/Img-Elemente
  await expect(preview.locator('script')).toHaveCount(0)
  await expect(preview.locator('img')).toHaveCount(0)

  // Umschalten auf „Volltext“ und zurück auf „Änderungen“
  await fullTab.click()
  await expect(fullTab).toHaveAttribute('aria-selected', 'true')
  await expect(preview.locator('.version-fulltext')).toContainText('Projektplan v2')
  await expect(preview.locator('.version-fulltext')).toContainText('Kontextblock Zeile 8')
  await expect(preview.locator('.diff-view')).toHaveCount(0)

  await diffTab.click()
  await expect(preview.locator('.diff-view')).toBeVisible()

  // v3 gegen v2: unveränderter Pfad erscheint nicht im Metadaten-Diff
  await rows.nth(0).locator('.version-toggle').click()
  const v3Preview = rows.nth(0).locator('.preview')
  await expect(v3Preview.locator('.diff-meta-group')).toContainText('−Titel: Projektplan v2')
  await expect(v3Preview.locator('.diff-meta-group')).toContainText('+Titel: Projektplan Final')
  await expect(v3Preview.locator('.diff-meta-group')).not.toContainText('Pfad:')
  await expect(v3Preview.locator('img')).toHaveCount(0)

  // Älteste Version (v1, kein Vorgänger): zeigt alle Zeilen als hinzugefügt + Volltext-Toggle
  await rows.nth(2).locator('.version-toggle').click()
  const v1Preview = rows.nth(2).locator('.preview')
  await expect(v1Preview).toContainText('Erste Version')
  await expect(v1Preview.locator('.diff-view > .diff-line-add').first()).toContainText('+Einleitung Zeile 1')

  expect(errors).toEqual([])
})

test('knowledge versions show content + metadata diff and fit 390px mobile cleanly', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))

  const mock = createVersionsMock()
  await mock.install(page)

  // Agent-Wissen: Diff für content + kind/scope + Einklappen >3 unveränderter Zeilen
  await page.goto('/knowledge')
  const card = page.locator('#k-k-diff')
  await expect(card).toBeVisible({ timeout: 15_000 })
  await card.getByRole('button', { name: 'Versionen' }).click()

  const kRows = card.locator('.versions > li')
  await expect(kRows).toHaveCount(2)
  await kRows.nth(0).locator('.version-toggle').click()

  const kPreview = kRows.nth(0).locator('.preview')
  await expect(kPreview.locator('.diff-meta-group')).toContainText('−Art: Referenz')
  await expect(kPreview.locator('.diff-meta-group')).toContainText('+Art: Fakt')
  await expect(kPreview.locator('.diff-meta-group')).toContainText('−Bereich: sync-v1')
  await expect(kPreview.locator('.diff-meta-group')).toContainText('+Bereich: sync-v2')

  const kCollapse = kPreview.getByRole('button', { name: '… 6 unveränderte Zeilen' })
  await expect(kCollapse).toBeVisible()
  await kCollapse.click()
  await expect(kPreview.locator('.diff-view > .diff-line-equal', { hasText: 'Zeile 3 unverändert' })).toBeVisible()

  await expect(kPreview.locator('.diff-view > .diff-line-remove').first()).toContainText('−Alt: Sync läuft manuell')
  await expect(kPreview.locator('.diff-view > .diff-line-remove').nth(1)).toContainText('−Schlusszeile')
  await expect(kPreview.locator('.diff-view > .diff-line-add').first()).toContainText('+Alt: Sync läuft alle 60 Sekunden')
  await expect(kPreview.locator('.diff-view > .diff-line-add').nth(1)).toContainText('+Schlusszeile <script>alert("k")</script>')
  await expect(kPreview.locator('script')).toHaveCount(0)

  const kNoOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  expect(kNoOverflow).toBe(true)

  // Mobile 390px: Notiz-Diff mit langem Umbruch ohne Overflow oder verdeckte Buttons
  await page.goto('/n/note-diff')
  await expect(page.locator('.title-input')).toHaveValue('Projektplan Final', { timeout: 15_000 })
  await page.locator('.details .tabs button', { hasText: 'Versionen' }).click()
  await page.locator('.details .versions > li').nth(1).locator('.version-toggle').click()
  const notePreview = page.locator('.details .preview')
  await expect(notePreview).toBeVisible()

  const noteNoOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  expect(noteNoOverflow).toBe(true)

  const fitsViewport = await notePreview.evaluate((el) => {
    const rect = el.getBoundingClientRect()
    return rect.right <= window.innerWidth + 1 && el.scrollWidth <= el.clientWidth + 1
  })
  expect(fitsViewport).toBe(true)

  if (SCREENSHOT_DIR) {
    await notePreview.scrollIntoViewIfNeeded()
    await page.screenshot({ path: `${SCREENSHOT_DIR}/note-diff-390x800.png` })
  }

  expect(errors).toEqual([])
})
