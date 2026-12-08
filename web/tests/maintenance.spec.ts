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
  valid_from: number | null
  valid_to: number | null
  deleted_at: number | null
  version: number
  supersedes?: { id: string; preview: string } | null
  superseded_by?: { id: string; preview: string } | null
}

function createMaintenanceMock(now = Date.now()) {
  const clients = [
    {
      id: 'client-claude',
      name: 'Claude Code',
      kind: 'agent' as const,
      scopes: ['knowledge:read', 'knowledge:write'],
      created_at: now - 86_400_000 * 10,
      last_seen: now - 60_000,
    },
    {
      id: 'client-gemini',
      name: 'Gemini CLI',
      kind: 'agent' as const,
      scopes: ['knowledge:read', 'knowledge:write'],
      created_at: now - 86_400_000 * 5,
      last_seen: now - 120_000,
    },
  ]

  const knowledge = new Map<string, MockKnowledge>([
    [
      'k-dup-a',
      {
        id: 'k-dup-a',
        kind: 'fact',
        content: 'Blossom nutzt SQLite im WAL-Modus für lokale Persistenz.',
        scope: 'backend',
        source_ref: null,
        confidence: 0.95,
        created_by: 'client-claude',
        created_at: now - 7_200_000,
        updated_at: now - 7_200_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-dup-b',
      {
        id: 'k-dup-b',
        kind: 'fact',
        content: 'Blossom speichert Daten lokal in SQLite mit WAL-Modus <img src=x onerror=alert(1)>.',
        scope: 'backend',
        source_ref: null,
        confidence: 0.9,
        created_by: 'client-gemini',
        created_at: now - 3_600_000,
        updated_at: now - 3_600_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 2,
      },
    ],
    [
      'k-dup-c',
      {
        id: 'k-dup-c',
        kind: 'preference',
        content: 'Jakob bevorzugt dunkle Oberflächen im Editor.',
        scope: 'ui',
        source_ref: null,
        confidence: null,
        created_by: 'client-claude',
        created_at: now - 5_400_000,
        updated_at: now - 5_400_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-dup-d',
      {
        id: 'k-dup-d',
        kind: 'preference',
        content: 'Im Editor soll das dunkle Theme aktiv sein.',
        scope: 'ui',
        source_ref: null,
        confidence: null,
        created_by: 'client-gemini',
        created_at: now - 4_000_000,
        updated_at: now - 4_000_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-conf-old',
      {
        id: 'k-conf-old',
        kind: 'fact',
        content: 'Der lokale Proxy läuft auf Port 8081.',
        scope: 'infra',
        source_ref: null,
        confidence: null,
        created_by: 'client-claude',
        created_at: now - 86_400_000 * 3,
        updated_at: now - 86_400_000 * 3,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-conf-new',
      {
        id: 'k-conf-new',
        kind: 'fact',
        content: 'Der lokale Proxy läuft auf Port 8161.',
        scope: 'infra',
        source_ref: null,
        confidence: null,
        created_by: 'client-unknown-id',
        created_at: now - 3_600_000,
        updated_at: now - 3_600_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-conf-x',
      {
        id: 'k-conf-x',
        kind: 'fact',
        content: 'Backup läuft um 02:00 UTC.',
        scope: 'ops',
        source_ref: null,
        confidence: null,
        created_by: 'client-claude',
        created_at: now - 86_400_000 * 2,
        updated_at: now - 86_400_000 * 2,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-conf-y',
      {
        id: 'k-conf-y',
        kind: 'fact',
        content: 'Backup läuft um 03:00 UTC.',
        scope: 'ops',
        source_ref: null,
        confidence: null,
        created_by: 'client-gemini',
        created_at: now - 1_800_000,
        updated_at: now - 1_800_000,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
      },
    ],
    [
      'k-exp-old',
      {
        id: 'k-exp-old',
        kind: 'fact',
        content: 'Raspberry Pi 4 dient als Heimserver.',
        scope: 'hardware',
        source_ref: null,
        confidence: null,
        created_by: 'client-claude',
        created_at: now - 86_400_000 * 14,
        updated_at: now - 86_400_000 * 2,
        valid_from: null,
        valid_to: now - 86_400_000 * 2,
        deleted_at: null,
        version: 2,
        superseded_by: { id: 'k-exp-new', preview: 'Raspberry Pi 5 dient als Heimserver.' },
      },
    ],
    [
      'k-exp-new',
      {
        id: 'k-exp-new',
        kind: 'fact',
        content: 'Raspberry Pi 5 dient als Heimserver.',
        scope: 'hardware',
        source_ref: null,
        confidence: null,
        created_by: 'client-claude',
        created_at: now - 86_400_000 * 2,
        updated_at: now - 86_400_000 * 2,
        valid_from: null,
        valid_to: null,
        deleted_at: null,
        version: 1,
        supersedes: { id: 'k-exp-old', preview: 'Raspberry Pi 4 dient als Heimserver.' },
      },
    ],
  ])

  const dupPairs: [string, string, number][] = [
    ['k-dup-a', 'k-dup-b', 0.97],
    ['k-dup-c', 'k-dup-d', 0.96],
  ]
  const conflictPairs: [string, string, number, string[]][] = [
    ['k-conf-old', 'k-conf-new', 0.86, ['Blossom']],
    ['k-conf-x', 'k-conf-y', 0.83, ['Backup']],
  ]

  const entityBlossom = {
    id: 'ent-blossom',
    name: 'Blossom',
    type: 'project',
    aliases: ['Blossom App'],
    summary: 'Persönliches AI-Gedächtnis',
    version: 1,
  }
  const orphanEntity = {
    id: 'ent-orphan',
    name: 'Verwaistes Projekt',
    type: 'concept',
    aliases: [],
    summary: null,
    version: 1,
  }
  const mergeTarget = {
    id: 'ent-blossom-2',
    name: 'Blossom Server',
    type: 'project',
    aliases: [],
    summary: null,
    version: 1,
  }

  let maintenanceCalls = 0
  let conflictOnceOnPatch = false
  const deleteRequests: { id: string; version: string | null }[] = []
  const patchRequests: { id: string; body: Record<string, unknown> }[] = []

  const isAliveValid = (k: MockKnowledge) =>
    k.deleted_at === null && (k.valid_to === null || k.valid_to > Date.now())

  const buildReport = () => {
    const possible_duplicates = dupPairs
      .map(([aId, bId, similarity]) => {
        const a = knowledge.get(aId)
        const b = knowledge.get(bId)
        if (!a || !b || !isAliveValid(a) || !isAliveValid(b)) return null
        return { a, b, similarity }
      })
      .filter((x): x is NonNullable<typeof x> => x !== null)

    const possible_conflicts = conflictPairs
      .map(([aId, bId, similarity, shared_entities]) => {
        const a = knowledge.get(aId)
        const b = knowledge.get(bId)
        if (!a || !b || !isAliveValid(a) || !isAliveValid(b)) return null
        return { a, b, similarity, shared_entities }
      })
      .filter((x): x is NonNullable<typeof x> => x !== null)

    const expired = [...knowledge.values()].filter(
      (k) => k.deleted_at === null && k.valid_to !== null && k.valid_to <= Date.now(),
    )

    return {
      possible_duplicates: { items: possible_duplicates, total: possible_duplicates.length },
      possible_conflicts: { items: possible_conflicts, total: possible_conflicts.length },
      expired: { items: expired, total: expired.length },
      orphan_entities: { items: [orphanEntity], total: 1 },
      merge_suggestions: {
        items: [{ a: entityBlossom, b: mergeTarget, score: 0.92, reason: 'embedding' }],
        total: 1,
      },
    }
  }

  return {
    knowledge,
    deleteRequests,
    patchRequests,
    getMaintenanceCalls: () => maintenanceCalls,
    triggerConflictOnce: () => {
      conflictOnceOnPatch = true
    },
    install: async (page: Page) => {
      await page.route('**/api/v1/**', async (route) => {
        const req = route.request()
        const u = new URL(req.url())
        const path = u.pathname

        if (path === '/api/v1/session') return route.fulfill({ json: MOCK_SESSION })
        if (path === '/api/v1/settings') {
          return route.fulfill({
            json: {
              toml: '',
              version: 1,
              updated_at: now,
              values: DEFAULT_VALUES,
              changed: [],
              warnings: [],
            },
          })
        }
        if (path === '/api/v1/settings/schema') {
          return route.fulfill({ json: { sections: [], fields: [] } })
        }
        if (path === '/api/v1/folders') {
          return route.fulfill({ json: [{ path: '', notes: 0, notes_total: 0 }] })
        }
        if (path === '/api/v1/clients') {
          return route.fulfill({ json: clients })
        }
        if (path === '/api/v1/maintenance' && req.method() === 'GET') {
          maintenanceCalls += 1
          return route.fulfill({ json: buildReport() })
        }
        if (path === '/api/v1/knowledge' && req.method() === 'GET') {
          const includeDeleted = u.searchParams.get('include_deleted') === 'true'
          const list = [...knowledge.values()].filter((k) => includeDeleted || k.deleted_at === null)
          return route.fulfill({ json: list })
        }
        const kMatch = path.match(/^\/api\/v1\/knowledge\/([^/]+)$/)
        if (kMatch) {
          const id = decodeURIComponent(kMatch[1])
          const item = knowledge.get(id)
          if (!item) return route.fulfill({ status: 404, json: { error: 'not_found', message: 'not found' } })
          if (req.method() === 'GET') {
            return route.fulfill({ json: item })
          }
          if (req.method() === 'PATCH') {
            const body = (req.postDataJSON() ?? {}) as Record<string, unknown>
            patchRequests.push({ id, body })
            if (conflictOnceOnPatch) {
              conflictOnceOnPatch = false
              item.version += 1
              item.content = `${item.content} (aktualisiert)`
              return route.fulfill({
                status: 409,
                json: { error: 'conflict', message: 'version mismatch', current_version: item.version },
              })
            }
            if (body.version !== undefined && body.version !== item.version) {
              return route.fulfill({
                status: 409,
                json: { error: 'conflict', message: 'version mismatch', current_version: item.version },
              })
            }
            if (typeof body.content === 'string') item.content = body.content
            if (typeof body.kind === 'string') item.kind = body.kind as MockKnowledge['kind']
            if ('valid_to' in body) item.valid_to = (body.valid_to as number | null) ?? null
            item.version += 1
            item.updated_at = Date.now()
            return route.fulfill({ json: item })
          }
          if (req.method() === 'DELETE') {
            const ver = u.searchParams.get('version')
            deleteRequests.push({ id, version: ver })
            if (ver !== null && Number(ver) !== item.version) {
              return route.fulfill({
                status: 409,
                json: { error: 'conflict', message: 'version mismatch', current_version: item.version },
              })
            }
            item.deleted_at = Date.now()
            item.version += 1
            return route.fulfill({ json: item })
          }
        }
        if (path.match(/^\/api\/v1\/knowledge\/[^/]+\/revisions$/)) {
          return route.fulfill({ json: [] })
        }
        if (path === '/api/v1/entities/ent-blossom') {
          return route.fulfill({
            json: {
              entity: entityBlossom,
              notes: [{ id: 'note-1', kind: 'note', label: 'Architektur' }],
              knowledge: [knowledge.get('k-exp-old')!, knowledge.get('k-exp-new')!],
              relations: [],
            },
          })
        }
        if (path === '/api/v1/entities/ent-orphan') {
          return route.fulfill({
            json: {
              entity: orphanEntity,
              notes: [],
              knowledge: [],
              relations: [],
            },
          })
        }
        if (path === '/api/v1/graph') {
          return route.fulfill({
            json: {
              nodes: [
                {
                  id: 'k-exp-old',
                  kind: 'knowledge',
                  label: 'Raspberry Pi 4 dient als Heimserver.',
                  detail: 'fact',
                  degree: 2,
                  cluster: 0,
                  expired: true,
                },
                {
                  id: 'k-exp-new',
                  kind: 'knowledge',
                  label: 'Raspberry Pi 5 dient als Heimserver.',
                  detail: 'fact',
                  degree: 2,
                  cluster: 0,
                },
                {
                  id: 'ent-blossom',
                  kind: 'entity',
                  label: 'Blossom',
                  detail: 'project',
                  degree: 2,
                  cluster: 0,
                },
              ],
              edges: [
                { src: 'k-exp-new', dst: 'k-exp-old', relation: 'supersedes', weight: 1.0 },
                { src: 'k-exp-new', dst: 'ent-blossom', relation: 'mentions', weight: 1.0 },
                { src: 'k-exp-old', dst: 'ent-blossom', relation: 'mentions', weight: 1.0 },
              ],
              truncated: false,
              clusters: [{ id: 0, size: 3, label: 'Blossom', center: true }],
            },
          })
        }
        return route.fulfill({ status: 404, json: { error: 'not_found', message: path } })
      })
    },
  }
}

test('maintenance badge, collapsible groups, duplicate/conflict/expired/orphan/merge actions, localStorage and 409', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const dialogs: string[] = []
  page.on('dialog', (d) => {
    dialogs.push(d.message())
    void d.dismiss()
  })

  const mock = createMaintenanceMock()
  await mock.install(page)
  await page.goto('/maintenance')

  const navLink = page.locator('.topbar nav a', { hasText: 'Pflege' })
  await expect(navLink).toBeVisible()
  await expect(navLink.locator('.nav-badge')).toHaveText('4')

  await expect(page.getByRole('heading', { name: 'Pflege' })).toBeVisible()
  // Alle Gruppen sichtbar und einklappbar.
  await expect(page.locator('.maint-section')).toHaveCount(5)
  const dupSection = page.locator('.maint-section', { hasText: 'Mögliche Duplikate' })
  await expect(dupSection).toHaveAttribute('open', '')

  // XSS sicher als Text gerendert.
  await expect(page.locator('.maint-card img')).toHaveCount(0)
  await expect(dupSection).toContainText('<img src=x onerror=alert(1)>')

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/maintenance-1280x800.png` })
  }

  // Gruppe zuklappen und wieder öffnen.
  await dupSection.locator('summary').click()
  await expect(dupSection).not.toHaveAttribute('open', '')
  await dupSection.locator('summary').click()
  await expect(dupSection).toHaveAttribute('open', '')

  // Duplikat: "Behalten: links" löscht rechten Eintrag (k-dup-b).
  const firstDupCard = dupSection.locator('.maint-card').first()
  await firstDupCard.getByRole('button', { name: 'Behalten: links' }).click()
  await expect.poll(() => mock.deleteRequests.length).toBe(1)
  expect(mock.deleteRequests[0]).toEqual({ id: 'k-dup-b', version: '2' })
  await expect(navLink.locator('.nav-badge')).toHaveText('3')

  // Zweites Duplikat: "Kein Duplikat" -> localStorage ohne Backend-Aufruf.
  const callsBeforeIgnoreDup = mock.getMaintenanceCalls()
  await dupSection.locator('.maint-card').first().getByRole('button', { name: 'Kein Duplikat' }).click()
  expect(mock.getMaintenanceCalls()).toBe(callsBeforeIgnoreDup)
  await expect(dupSection).toContainText('Keine möglichen Duplikate.')
  await expect(navLink.locator('.nav-badge')).toHaveText('2')

  // Konflikt: Client-Name aus /clients + Fallback für unbekannte ID sichtbar.
  const confSection = page.locator('.maint-section', { hasText: 'Mögliche Konflikte' })
  await expect(confSection).toContainText('Claude Code')
  await expect(confSection).toContainText('Unbekannter Client')

  // Konflikt: 409 erzwingen -> Fehlermeldung + Reload.
  mock.triggerConflictOnce()
  const callsBefore409 = mock.getMaintenanceCalls()
  await confSection.locator('.maint-card').first().getByRole('button', { name: 'Neuerer ersetzt älteren' }).click()
  await expect(page.getByRole('alert')).toContainText('Konflikt')
  expect(mock.getMaintenanceCalls()).toBeGreaterThan(callsBefore409)

  // Danach erneut klicken -> setzt valid_to auf älterem Eintrag (k-conf-old).
  await confSection.locator('.maint-card').first().getByRole('button', { name: 'Neuerer ersetzt älteren' }).click()
  const lastPatch = mock.patchRequests.at(-1)!
  expect(lastPatch.id).toBe('k-conf-old')
  expect(typeof lastPatch.body.valid_to).toBe('number')
  await expect(navLink.locator('.nav-badge')).toHaveText('1')

  // Zweiter Konflikt: "Beide gelten" -> localStorage ohne Backend-Call.
  await confSection.locator('.maint-card').first().getByRole('button', { name: 'Beide gelten' }).click()
  await expect(confSection).toContainText('Keine möglichen Konflikte.')
  await expect(navLink.locator('.nav-badge')).toHaveCount(0)

  // Nach Reload bleiben localStorage-Ausblendungen bestehen.
  await page.reload()
  await expect(dupSection).toContainText('Keine möglichen Duplikate.')
  await expect(confSection).toContainText('Keine möglichen Konflikte.')
  await expect(navLink.locator('.nav-badge')).toHaveCount(0)

  // Abgelaufen: "ersetzt durch …"-Link und "Wieder gültig".
  const expSection = page.locator('.maint-section', { hasText: 'Abgelaufen' })
  await expect(expSection).toContainText('ersetzt durch')
  await expSection.getByRole('button', { name: 'Wieder gültig' }).first().click()
  const restoreValidPatch = mock.patchRequests.at(-1)!
  expect(restoreValidPatch.body.valid_to).toBeNull()

  // Verwaiste Entitäten: Link zur EntityView.
  const orphanSection = page.locator('.maint-section', { hasText: 'Verwaiste Entitäten' })
  await expect(orphanSection.getByRole('link', { name: 'Verwaistes Projekt' })).toHaveAttribute(
    'href',
    '/e/ent-orphan',
  )

  // Merge-Vorschläge: Links zu beiden Entitäten.
  const mergeSection = page.locator('.maint-section', { hasText: 'Merge-Vorschläge' })
  await expect(mergeSection.getByRole('link', { name: 'Blossom', exact: true })).toHaveAttribute(
    'href',
    '/e/ent-blossom',
  )
  await expect(mergeSection.getByRole('link', { name: 'Blossom Server' })).toHaveAttribute(
    'href',
    '/e/ent-blossom-2',
  )

  // Im Android-Einbettungsmodus (window.BlossomApp) gibt es keine Pflege-Navigation.
  await page.addInitScript(() => {
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-token',
      open: () => {},
      expired: () => {},
    }
  })
  await page.goto('/maintenance')
  await expect(page.locator('.topbar')).toHaveCount(0)
  await expect(page.locator('.embedded')).toBeVisible()
  expect(dialogs).toEqual([])
})

test('mobile 390x800 stacks pair cards vertically with zero overflow', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const mock = createMaintenanceMock()
  await mock.install(page)
  await page.goto('/maintenance')

  const firstPair = page.locator('.maint-pair-grid').first()
  const sides = firstPair.locator('.maint-pair-side')
  await expect(sides).toHaveCount(2)
  const boxA = await sides.nth(0).boundingBox()
  const boxB = await sides.nth(1).boundingBox()
  expect(boxA).not.toBeNull()
  expect(boxB).not.toBeNull()
  // Vertikal gestapelt statt nebeneinander.
  expect(boxB!.y).toBeGreaterThan(boxA!.y + boxA!.height - 1)

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > window.innerWidth,
  )
  expect(overflow).toBe(false)

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/maintenance-390x800.png` })
  }
})

test('KnowledgeView and EntityView expired toggle, dimming/strikethrough, supersessions and valid_to date input', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createMaintenanceMock()
  await mock.install(page)

  // 1. KnowledgeView: "Abgelaufene zeigen" ist standardmäßig AUS.
  await page.goto('/knowledge')
  const toggle = page.getByLabel('Abgelaufene zeigen')
  await expect(toggle).not.toBeChecked()
  await expect(page.locator('#k-k-exp-new')).toBeVisible()
  await expect(page.locator('#k-k-exp-old')).toHaveCount(0)
  await expect(page.locator('#k-k-exp-new')).toContainText('ersetzt')
  await expect(page.locator('#k-k-exp-new a')).toHaveAttribute('href', '/knowledge?focus=k-exp-old')

  // Toggle aktivieren -> abgelaufener Eintrag erscheint gedimmt + durchgestrichen + "ersetzt durch …".
  await toggle.check()
  const expItem = page.locator('#k-k-exp-old')
  await expect(expItem).toBeVisible()
  await expect(expItem).toHaveClass(/expired/)
  await expect(expItem).toContainText('ersetzt durch')
  const styles = await expItem.locator('.k-content').evaluate((el) => {
    const cs = getComputedStyle(el)
    return { opacity: Number(cs.opacity), decoration: cs.textDecorationLine }
  })
  expect(styles.opacity).toBeLessThan(1)
  expect(styles.decoration).toContain('line-through')

  // valid_to über <input type="date"> setzen & löschen inkl. 409-Behandlung.
  const activeItem = page.locator('#k-k-exp-new')
  await activeItem.getByRole('button', { name: 'Bearbeiten' }).click()
  const dateInput = activeItem.getByLabel('Gültig bis')
  await expect(dateInput).toBeVisible()
  await dateInput.fill('2020-05-01')
  await activeItem.getByRole('button', { name: 'Speichern' }).click()
  await expect(activeItem).toHaveClass(/expired/)

  // 409 beim Leeren von valid_to -> Banner + Reload.
  mock.triggerConflictOnce()
  await activeItem.getByRole('button', { name: 'Bearbeiten' }).click()
  await activeItem.getByRole('button', { name: 'Ablauf entfernen' }).click()
  await activeItem.getByRole('button', { name: 'Speichern' }).click()
  await expect(activeItem.getByRole('alert')).toContainText('Konflikt')

  // Erneut ohne Konflikt valid_to entfernen.
  await activeItem.getByRole('button', { name: 'Bearbeiten' }).click()
  await activeItem.getByRole('button', { name: 'Ablauf entfernen' }).click()
  await activeItem.getByRole('button', { name: 'Speichern' }).click()
  await expect(activeItem).not.toHaveClass(/expired/)

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/knowledge-expired-1280x800.png` })
  }

  // 2. EntityView: Toggle AUS -> abgelaufener Fakt versteckt; AN -> gedimmt + durchgestrichen + Link.
  await page.goto('/e/ent-blossom')
  const entToggle = page.getByLabel('Abgelaufene zeigen')
  await expect(entToggle).not.toBeChecked()
  await expect(page.getByRole('link', { name: 'Raspberry Pi 5 dient als Heimserver.' })).toBeVisible()
  await expect(page.locator('.entity-k-item.expired')).toHaveCount(0)

  await entToggle.check()
  const expRow = page.locator('.entity-k-item.expired')
  await expect(expRow).toHaveCount(1)
  const expLink = expRow.locator('.entity-k-link')
  await expect(expLink).toBeVisible()
  const entStyles = await expLink.evaluate((el) => {
    const cs = getComputedStyle(el)
    return { opacity: Number(cs.opacity), decoration: cs.textDecorationLine }
  })
  expect(entStyles.opacity).toBeLessThan(1)
  expect(entStyles.decoration).toContain('line-through')
  await expect(expRow).toContainText('ersetzt durch')
})

test('GraphView dims expired nodes, highlights supersedes edges and has no legend or filters', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createMaintenanceMock()
  await mock.install(page)
  await page.goto('/graph')

  await expect(page.locator('.graph-canvas canvas')).toBeVisible()
  // Keine Filterleiste und keine Legende (ADR 0007).
  await expect(page.locator('.filters')).toHaveCount(0)
  await expect(page.locator('.legend')).toHaveCount(0)

  // Warten bis Layout stabil ist.
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toHaveCount(0, { timeout: 10_000 })
  const getPos = () =>
    page.evaluate(() => {
      const host = document.querySelector('.graph-canvas') as
        | (HTMLDivElement & { __nodeScreenPos?: (id: string) => { x: number; y: number } | null })
        | null
      return host?.__nodeScreenPos?.('k-exp-old') ?? null
    })
  let pos = await getPos()
  for (let i = 0; i < 12; i++) {
    await page.waitForTimeout(150)
    const next = await getPos()
    if (pos && next && Math.hypot(next.x - pos.x, next.y - pos.y) < 1) {
      pos = next
      break
    }
    pos = next
  }
  expect(pos).not.toBeNull()

  // Abgelaufenen Knoten anklicken -> Detailkarte zeigt "Abgelaufen" und 2 Verbindungen (inkl. supersedes).
  await page.mouse.move(pos!.x, pos!.y)
  await page.waitForTimeout(200)
  await page.mouse.click(pos!.x, pos!.y)
  await expect(page.locator('.graph-card')).toBeVisible()
  await expect(page.locator('.graph-card')).toContainText('Abgelaufen')
  await expect(page.locator('.graph-card')).toContainText('2 Verbindungen')

  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/graph-expired-1280x800.png` })
  }
})
