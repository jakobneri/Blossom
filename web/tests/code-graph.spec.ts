import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_VALUES } from '../src/settingsDefaults.ts'

const NOW = Date.now()

const MOCK_SESSION = {
  user_id: '01950000-0000-7000-8000-000000000001',
  email: 'jakob@example.com',
  name: 'Jakob',
  role: 'owner',
  csrf_token: 'mock-csrf',
  expires_at: 2_000_000_000_000,
}

const MOCK_MAIN_GRAPH = {
  nodes: [
    {
      id: 'ent-blossom',
      kind: 'entity',
      label: 'Blossom',
      detail: 'Projekt',
      degree: 3,
      cluster: 0,
    },
    {
      id: 'note-1',
      kind: 'note',
      label: 'Architektur',
      detail: 'Projekte/Blossom.md',
      degree: 1,
      cluster: 0,
    },
    {
      id: 'note-2',
      kind: 'note',
      label: 'Roadmap',
      detail: 'Projekte/Roadmap.md',
      degree: 1,
      cluster: 0,
    },
    {
      id: 'cg-blossom',
      kind: 'code',
      label: 'Blossom',
      detail: '6 Symbole',
      updated_at: NOW - 5 * 60_000,
      degree: 1,
      cluster: 0,
    },
  ],
  edges: [
    { src: 'note-1', dst: 'ent-blossom', relation: 'mentions', weight: 1.0 },
    { src: 'note-2', dst: 'ent-blossom', relation: 'mentions', weight: 1.0 },
    { src: 'cg-blossom', dst: 'ent-blossom', relation: 'about', weight: 1.0 },
  ],
  truncated: false,
  clusters: [{ id: 0, size: 4, label: 'Blossom', center: true }],
}

const MOCK_CODE_GRAPH = {
  graph: {
    id: 'cg-blossom',
    name: 'Blossom',
    repo_url: 'https://github.com/jakobneri/Blossom',
    built_at_commit: 'a1b2c3d4e5f6',
    graphify_version: '0.3.2',
    entity_id: 'ent-blossom',
    node_count: 6,
    edge_count: 6,
    version: 1,
    created_at: NOW - 3600_000,
    updated_at: NOW - 5 * 60_000,
    deleted_at: null,
  },
  nodes: [
    {
      id: 'src/lib.rs',
      kind: 'file',
      label: 'lib.rs',
      source_file: 'src/lib.rs',
      source_location: null,
      degree: 2,
      cluster: 0,
    },
    {
      id: 'src/service.rs::CodeGraphService',
      kind: 'struct',
      label: 'CodeGraphService',
      source_file: 'src/service.rs',
      source_location: 'L18-L95',
      degree: 2,
      cluster: 0,
    },
    {
      id: 'src/service.rs::import_code_graph',
      kind: 'function',
      label: 'import_code_graph',
      source_file: 'src/service.rs',
      source_location: 'L42-L88',
      degree: 2,
      cluster: 0,
    },
    {
      id: 'src/api.rs::Router',
      kind: 'class',
      label: 'Router',
      source_file: 'src/api.rs',
      source_location: 'L10-L35',
      degree: 2,
      cluster: 1,
    },
    {
      id: 'src/api.rs::get_graph',
      kind: 'method',
      label: 'get_graph',
      source_file: 'src/api.rs',
      source_location: 'L40-L65',
      degree: 3,
      cluster: 1,
    },
    {
      id: 'docs/spec.md',
      kind: 'docs',
      label: 'spec.md',
      source_file: 'docs/spec.md',
      source_location: 'L145-L270',
      degree: 1,
      cluster: 1,
    },
  ],
  edges: [
    {
      src: 'src/lib.rs',
      dst: 'src/service.rs::CodeGraphService',
      relation: 'contains',
      confidence: 'EXTRACTED',
      weight: 1.0,
    },
    {
      src: 'src/service.rs::CodeGraphService',
      dst: 'src/service.rs::import_code_graph',
      relation: 'defines',
      confidence: 'EXTRACTED',
      weight: 1.0,
    },
    {
      src: 'src/api.rs::get_graph',
      dst: 'src/service.rs::import_code_graph',
      relation: 'calls',
      confidence: 'INFERRED',
      weight: 0.7,
    },
    {
      src: 'src/api.rs::Router',
      dst: 'src/api.rs::get_graph',
      relation: 'routes_to',
      confidence: 'EXTRACTED',
      weight: 1.0,
    },
    {
      src: 'docs/spec.md',
      dst: 'src/api.rs::get_graph',
      relation: 'documents',
      confidence: 'AMBIGUOUS',
      weight: 0.4,
    },
    {
      src: 'src/lib.rs',
      dst: 'src/api.rs::Router',
      relation: 'imports',
      confidence: 'INFERRED',
      weight: 0.7,
    },
  ],
  truncated: false,
  clusters: [
    { id: 0, size: 3, label: 'src/service.rs', center: false },
    { id: 1, size: 3, label: 'src/api.rs', center: false },
  ],
}

const SECOND_CODE_GRAPH = {
  id: 'cg-helper',
  name: 'HelperLib',
  repo_url: null,
  built_at_commit: '9988776655',
  graphify_version: '0.4.0',
  entity_id: null,
  node_count: 14,
  edge_count: 22,
  version: 1,
  created_at: NOW - 86_400_000,
  updated_at: NOW - 2 * 3600_000,
  deleted_at: null,
}

const HIDDEN_NODE = {
  id: 'src/hidden.rs::secret_leaf',
  kind: 'function',
  label: 'secret_leaf',
  source_file: 'src/hidden.rs',
  source_location: 'L12-L24',
  degree: 1,
  cluster: 0,
}

const MOCK_SYMBOL_HITS = [
  ...MOCK_CODE_GRAPH.nodes.map((n) => ({
    graph_id: 'cg-blossom',
    graph_name: 'Blossom',
    key: n.id,
    label: n.label,
    kind: n.kind,
    source_file: n.source_file,
    source_location: n.source_location,
    degree: n.degree,
  })),
  {
    graph_id: 'cg-blossom',
    graph_name: 'Blossom',
    key: HIDDEN_NODE.id,
    label: HIDDEN_NODE.label,
    kind: HIDDEN_NODE.kind,
    source_file: HIDDEN_NODE.source_file,
    source_location: HIDDEN_NODE.source_location,
    degree: HIDDEN_NODE.degree,
  },
  {
    graph_id: 'cg-blossom',
    graph_name: 'Blossom',
    key: 'xss-node',
    label: 'get_<img src=x onerror=alert(1)>',
    kind: 'function',
    source_file: 'src/<script>.rs',
    source_location: 'L1',
    degree: 1,
  },
  {
    graph_id: 'cg-blossom',
    graph_name: 'Blossom',
    key: 'src/lib.rs::onlycode_fn',
    label: 'onlycode_fn',
    kind: 'function',
    source_file: 'src/lib.rs',
    source_location: 'L5',
    degree: 1,
  },
]

interface MockOptions {
  emptyCodeGraphs?: boolean
  truncated?: boolean
  initialCodeGraphs?: (typeof MOCK_CODE_GRAPH.graph)[]
  conflictOnceIds?: string[]
  onDeleteRequest?: (info: { id: string; version: string | null; auth: string | null }) => void
}

async function mockApi(page: Page, opts: MockOptions = {}) {
  let codeGraphs = opts.emptyCodeGraphs
    ? []
    : (opts.initialCodeGraphs ?? [MOCK_CODE_GRAPH.graph, SECOND_CODE_GRAPH]).map((g) => ({ ...g }))
  const conflictOnce = new Set(opts.conflictOnceIds ?? [])

  await page.route('**/api/v1/**', async (route) => {
    const req = route.request()
    const method = req.method()
    const url = new URL(req.url())
    const path = url.pathname
    if (path === '/api/v1/session') {
      return route.fulfill({ json: MOCK_SESSION })
    }
    if (path === '/api/v1/health') {
      return route.fulfill({
        json: { status: 'ok', version: 'test', uptime_secs: 1, embed_model: 'disabled', database: { ok: true } },
      })
    }
    if (path === '/api/v1/settings') {
      return route.fulfill({
        json: { toml: '', version: 0, updated_at: null, values: DEFAULT_VALUES, changed: [], warnings: [] },
      })
    }
    if (path === '/api/v1/settings/schema') {
      return route.fulfill({ json: { sections: [], fields: [] } })
    }
    if (path === '/api/v1/folders') {
      return route.fulfill({ json: [{ path: '', notes: 2, notes_total: 2 }] })
    }
    if (path === '/api/v1/folders/list') {
      return route.fulfill({
        json: {
          path: '',
          folders: [],
          notes: [
            {
              id: 'note-1',
              path: 'Projekte/Architektur.md',
              title: 'Architektur',
              tags: ['blossom'],
              source: 'web',
              updated_at: NOW - 10_000,
              version: 1,
            },
          ],
        },
      })
    }
    if (path === '/api/v1/notes/note-1') {
      return route.fulfill({
        json: {
          id: 'note-1',
          path: 'Projekte/Architektur.md',
          title: 'Architektur',
          body_md: '# Architektur',
          tags: [],
          source: 'web',
          created_at: NOW - 100_000,
          updated_at: NOW - 10_000,
          version: 1,
        },
      })
    }
    if (path === '/api/v1/notes/note-1/revisions') {
      return route.fulfill({ json: [] })
    }
    if (path === '/api/v1/notes/note-1/suggestions') {
      return route.fulfill({ json: { based_on: 0, tags: [], folder: null, links: [] } })
    }
    if (path === '/api/v1/search') {
      const q = (url.searchParams.get('q') ?? '').trim().toLowerCase()
      if (q === 'onlycode') return route.fulfill({ json: [] })
      return route.fulfill({
        json: [
          {
            id: 'note-1',
            kind: 'note',
            title: 'Architektur & Graph-Endpunkte',
            path: 'Projekte/Architektur.md',
            snippet: '… Endpunkt **get_**graph liefert Code-Graphen …',
            score: 0.9,
            source: 'web',
          },
        ],
      })
    }
    if (path === '/api/v1/graph') {
      return route.fulfill({ json: MOCK_MAIN_GRAPH })
    }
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
    if (path === '/api/v1/code-graphs' && method === 'GET') {
      return route.fulfill({ json: codeGraphs })
    }
    if (path.startsWith('/api/v1/code-graphs/') && method === 'DELETE') {
      const id = decodeURIComponent(path.slice('/api/v1/code-graphs/'.length))
      if (!id.includes('/') && id !== 'symbols') {
        opts.onDeleteRequest?.({
          id,
          version: url.searchParams.get('version'),
          auth: req.headers()['authorization'] ?? null,
        })
        const idx = codeGraphs.findIndex((g) => g.id === id)
        if (idx === -1) {
          return route.fulfill({ status: 404, json: { error: 'not_found', message: 'not found' } })
        }
        if (conflictOnce.has(id)) {
          conflictOnce.delete(id)
          const bumped = { ...codeGraphs[idx], version: codeGraphs[idx].version + 1 }
          codeGraphs[idx] = bumped
          return route.fulfill({
            status: 409,
            json: { error: 'conflict', message: 'version conflict', current_version: bumped.version },
          })
        }
        const [removed] = codeGraphs.splice(idx, 1)
        return route.fulfill({ json: { ...removed, deleted_at: NOW } })
      }
    }
    if (path === '/api/v1/code-graphs/symbols') {
      const q = (url.searchParams.get('q') ?? '').trim().toLowerCase()
      const graphFilter = url.searchParams.get('graph')
      const limit = Number(url.searchParams.get('limit') ?? '20')
      const hits = MOCK_SYMBOL_HITS.filter((h) => {
        if (graphFilter && h.graph_id !== graphFilter) return false
        return h.label.toLowerCase().includes(q) || (h.source_file ?? '').toLowerCase().includes(q)
      }).slice(0, limit)
      return route.fulfill({ json: hits })
    }
    if (path === '/api/v1/code-graphs/cg-blossom/graph') {
      const focus = url.searchParams.get('focus')
      if (!opts.truncated) {
        return route.fulfill({ json: MOCK_CODE_GRAPH })
      }
      if (focus === HIDDEN_NODE.id) {
        return route.fulfill({
          json: {
            ...MOCK_CODE_GRAPH,
            nodes: [...MOCK_CODE_GRAPH.nodes, HIDDEN_NODE],
            edges: [
              ...MOCK_CODE_GRAPH.edges,
              {
                src: HIDDEN_NODE.id,
                dst: 'src/lib.rs',
                relation: 'calls',
                confidence: 'EXTRACTED',
                weight: 1.0,
              },
            ],
            truncated: true,
          },
        })
      }
      return route.fulfill({
        json: {
          ...MOCK_CODE_GRAPH,
          truncated: true,
        },
      })
    }
    return route.fulfill({ status: 404, json: { error: 'not_found', message: path } })
  })
}

async function waitForGraphSettled(page: Page) {
  await expect(page.locator('.graph-canvas canvas')).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 15_000 })
  // Abwarten, bis zoomToFit(600, 60) nach dem Worker-Abschluss ruhig steht.
  await page.waitForTimeout(1000)
}

async function clickNode(page: Page, nodeId: string) {
  const getPos = () =>
    page.evaluate((id) => {
      const host = document.querySelector('.graph-canvas') as
        | (HTMLDivElement & { __nodeScreenPos?: (nid: string) => { x: number; y: number } | null })
        | null
      return host?.__nodeScreenPos?.(id) ?? null
    }, nodeId)

  let pos = await getPos()
  for (let i = 0; i < 10; i++) {
    await page.waitForTimeout(150)
    const next = await getPos()
    if (pos && next && Math.hypot(next.x - pos.x, next.y - pos.y) < 1) {
      pos = next
      break
    }
    pos = next
  }
  expect(pos, `Screen position for node ${nodeId}`).not.toBeNull()
  // three-render-objects aktualisiert hoverObj im nächsten rAF nach pointermove.
  await page.mouse.move(pos!.x, pos!.y)
  await page.waitForTimeout(180)
  await page.mouse.click(pos!.x, pos!.y)
}

const SCREENSHOT_DIR = process.env.BLOSSOM_SCREENSHOT_DIR

for (const vp of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'mobile', width: 390, height: 800 },
]) {
  test(`code graph flow (${vp.name} ${vp.width}x${vp.height})`, async ({ page }) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (msg.type() === 'error' && !msg.text().includes('status of 409')) errors.push(msg.text())
    })

    await page.setViewportSize({ width: vp.width, height: vp.height })
    await mockApi(page)

    await page.goto('/graph')
    await waitForGraphSettled(page)

    await clickNode(page, 'cg-blossom')
    const mainCard = page.locator('.graph-card')
    await expect(mainCard).toBeVisible()
    await expect(mainCard.locator('.kind-code')).toHaveText('Code-Graph')
    await expect(mainCard.locator('strong')).toHaveText('Blossom')
    await expect(mainCard).toContainText('6 Symbole')

    await mainCard.getByRole('button', { name: 'Code-Graph öffnen' }).click()
    await expect(page).toHaveURL(/\/code\/cg-blossom$/)
    await expect(page.locator('.graph-back')).toBeVisible()
    await expect(page.locator('.graph-back')).toContainText('Hauptgraph')
    await expect(page.locator('.graph-title')).toContainText('Blossom')
    await expect(page.locator('.graph-title')).toContainText('a1b2c3d')
    await expect(page.locator('.rail-nav a', { hasText: 'CODE' })).toHaveClass(/active/)
    await expect(page.locator('.rail-nav a', { hasText: 'GRAPH' })).not.toHaveClass(/active/)

    await waitForGraphSettled(page)
    await clickNode(page, 'src/service.rs::import_code_graph')

    const codeCard = page.locator('.graph-card')
    await expect(codeCard).toBeVisible()
    await expect(codeCard.locator('.kind-function')).toHaveText('Funktion')
    await expect(codeCard.locator('strong')).toHaveText('import_code_graph')
    await expect(codeCard.locator('.graph-loc')).toHaveText('src/service.rs:L42-L88')
    await expect(codeCard).toContainText('EXTRACTED')
    await expect(codeCard).toContainText('INFERRED')

    expect(errors).toEqual([])
  })

  test(`code menu, symbol search, and sidebar deep-link (${vp.name} ${vp.width}x${vp.height})`, async ({ page }) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (msg.type() === 'error' && !msg.text().includes('status of 409')) errors.push(msg.text())
    })

    await page.setViewportSize({ width: vp.width, height: vp.height })
    await mockApi(page)

    // 1. Menü „Code“ zwischen „Graph“ und „Agent-Wissen“
    await page.goto('/')
    await expect(page.locator('.rail-nav a .rail-label')).toHaveText([
      'NOTIZEN',
      'GRAPH',
      'CODE',
      'WISSEN',
      'PFLEGE',
      'STATISTIK',
      'KONFIG',
    ])

    if (vp.width < 700) await page.getByRole('button', { name: 'Menü' }).click()
    await page.locator('.rail-nav a', { hasText: 'CODE' }).click()
    await expect(page).toHaveURL(/\/code$/)
    await expect(page.locator('.rail-nav a', { hasText: 'CODE' })).toHaveClass(/active/)

    const items = page.locator('.code-graph-item')
    await expect(items).toHaveCount(2)
    await expect(items.first()).toContainText('Blossom')
    await expect(items.first()).toContainText('a1b2c3d')
    await expect(items.first()).toContainText('6 Symbole · 6 Kanten')
    await expect(items.first()).toContainText('aktualisiert vor')
    await expect(items.first().locator('.code-graph-repo')).toHaveAttribute(
      'href',
      'https://github.com/jakobneri/Blossom',
    )

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/code-list-${vp.width}x${vp.height}.png` })
    }

    // 2. Graph aus Liste öffnen -> Zurück führt zu /code
    await items.first().locator('.code-graph-title').click()
    await expect(page).toHaveURL(/\/code\/cg-blossom$/)
    await expect(page.locator('.graph-back')).toContainText('Code-Graphen')
    await waitForGraphSettled(page)

    // 3. Suchleiste im Code-Graph: Vorschläge anzeigen, Screenshot, per Tastatur wählen
    const graphSearch = page.locator('.graph-symbol-search input')
    await graphSearch.fill('import_')
    const suggestions = page.locator('.code-symbol-hits li[role="option"]')
    await expect(suggestions).toHaveCount(1)
    await expect(suggestions.first()).toContainText('import_code_graph')
    await expect(suggestions.first()).toContainText('src/service.rs:L42-L88')

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/code-graph-search-${vp.width}x${vp.height}.png` })
    }

    await graphSearch.press('Enter')
    const card = page.locator('.graph-card')
    await expect(card).toBeVisible()
    await expect(card.locator('strong')).toHaveText('import_code_graph')
    await expect(card.locator('.graph-loc')).toHaveText('src/service.rs:L42-L88')

    // Zurück zur Liste /code
    await page.locator('.graph-back').click()
    await expect(page).toHaveURL(/\/code$/)

    // 4. Seitenleisten-Suche: Gruppe „Code“, XSS-Schutz, Enter-Regel und Sprung per Deep-Link
    if (vp.width < 860) {
      await page.locator('.menu-toggle').click()
    }
    const sidebarSearch = page.locator('.sidebar .search input')
    await sidebarSearch.fill('get_')
    const sidebarHits = page.locator('.sidebar .hits')
    await expect(sidebarHits).toBeVisible()
    await expect(sidebarHits.locator('.hits-group')).toHaveText('Code')
    await expect(sidebarHits).toContainText('Architektur & Graph-Endpunkte')
    await expect(sidebarHits).toContainText('get_graph')
    await expect(sidebarHits).toContainText('Blossom · src/api.rs')
    // XSS-Schutz: HTML im Symbolnamen bleibt reiner Text.
    await expect(sidebarHits.locator('img')).toHaveCount(0)
    await expect(sidebarHits).toContainText('get_<img src=x onerror=alert(1)>')

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/sidebar-code-search-${vp.width}x${vp.height}.png` })
    }

    // Klick auf Code-Treffer springt per Deep-Link direkt aufs Symbol
    await sidebarHits.locator('button', { hasText: 'Blossom · src/api.rs' }).click()
    await expect(page).toHaveURL(/\/code\/cg-blossom\?symbol=src%2Fapi\.rs%3A%3Aget_graph/)
    await waitForGraphSettled(page)
    await expect(page.locator('.graph-card strong')).toHaveText('get_graph')
    await expect(page.locator('.graph-card .graph-loc')).toHaveText('src/api.rs:L40-L65')

    expect(errors).toEqual([])
  })
}

test('empty code list, sidebar Enter fallback, and truncated focus reload', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockApi(page, { emptyCodeGraphs: true, truncated: true })

  // Leere Liste zeigt Hinweis auf deploy/code/push-graph.sh
  await page.goto('/code')
  await expect(page.locator('.empty')).toContainText('deploy/code/push-graph.sh')

  // Enter mit normalen + Code-Treffern wählt den ersten normalen Treffer
  const sidebarSearch = page.locator('.sidebar .search input')
  await sidebarSearch.fill('get_')
  await expect(page.locator('.sidebar .hits')).toContainText('Architektur & Graph-Endpunkte')
  await sidebarSearch.press('Enter')
  await expect(page).toHaveURL(/\/n\/note-1$/)

  // Enter ohne normale Treffer wählt den ersten Code-Treffer
  await sidebarSearch.fill('onlycode')
  await expect(page.locator('.sidebar .hits .hits-group')).toHaveText('Code')
  await expect(page.locator('.sidebar .hits')).toContainText('onlycode_fn')
  await sidebarSearch.press('Enter')
  await expect(page).toHaveURL(/\/code\/cg-blossom\?symbol=src%2Flib\.rs%3A%3Aonlycode_fn$/)

  // Gekürzter Code-Graph lädt nicht vorhandenes Symbol über ?focus=<key> nach
  await page.goto('/code/cg-blossom')
  await waitForGraphSettled(page)
  const graphSearch = page.locator('.graph-symbol-search input')
  await graphSearch.fill('secret_')
  const suggestion = page.locator('.code-symbol-hits li[role="option"]', { hasText: 'secret_leaf' })
  await expect(suggestion).toBeVisible()
  await suggestion.click()
  await waitForGraphSettled(page)
  await expect(page.locator('.graph-card strong')).toHaveText('secret_leaf')
  await expect(page.locator('.graph-card .graph-loc')).toHaveText('src/hidden.rs:L12-L24')
})

test('android embed mode navigates between /graph and /code/{id} and supports symbol search', async ({ page }) => {
  await page.addInitScript(() => {
    const opened: { kind: string; id: string }[] = []
    ;(window as unknown as { __opened: typeof opened }).__opened = opened
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-bearer-token',
      open: (kind: string, id: string) => opened.push({ kind, id }),
      expired: () => {},
    }
  })

  await page.setViewportSize({ width: 390, height: 800 })
  await mockApi(page)

  await page.goto('/graph')
  await waitForGraphSettled(page)
  await clickNode(page, 'cg-blossom')

  await page.getByRole('button', { name: 'Code-Graph öffnen' }).click()
  await expect(page).toHaveURL(/\/code\/cg-blossom$/)
  await expect(page.locator('.embedded')).toBeVisible()
  await waitForGraphSettled(page)

  // Symbolsuche im Embed-Modus
  const graphSearch = page.locator('.graph-symbol-search input')
  await graphSearch.fill('import_')
  await expect(page.locator('.code-symbol-hits li[role="option"]')).toHaveCount(1)
  await page.locator('.code-symbol-hits li[role="option"]').first().click()
  await expect(page.locator('.graph-card .graph-loc')).toHaveText('src/service.rs:L42-L88')

  await page.locator('.graph-back').click()
  await expect(page).toHaveURL(/\/graph$/)

  const opened = await page.evaluate(() => (window as unknown as { __opened: unknown[] }).__opened)
  expect(opened).toEqual([])
})

for (const vp of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'mobile', width: 390, height: 800 },
]) {
  test(`delete code graph, cancel, XSS safety, and 409 conflict (${vp.name} ${vp.width}x${vp.height})`, async ({
    page,
  }) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (msg.type() === 'error' && !msg.text().includes('status of 409')) errors.push(msg.text())
    })

    const xssGraph = {
      ...SECOND_CODE_GRAPH,
      id: 'cg-xss',
      name: 'Repo<img src=x onerror=alert(1)>VeryLongNameForMobileLayoutCheck',
      version: 3,
    }
    const deleted: { id: string; version: string | null }[] = []

    await page.setViewportSize({ width: vp.width, height: vp.height })
    await mockApi(page, {
      initialCodeGraphs: [MOCK_CODE_GRAPH.graph, xssGraph],
      conflictOnceIds: ['cg-xss'],
      onDeleteRequest: ({ id, version }) => deleted.push({ id, version }),
    })

    await page.goto('/code')
    const items = page.locator('.code-graph-item')
    await expect(items).toHaveCount(2)

    // XSS-Schutz in Liste + kein horizontales Überlaufen auf 390px
    await expect(items.nth(1).locator('.code-graph-title')).toContainText(xssGraph.name)
    await expect(items.nth(1).locator('img')).toHaveCount(0)
    const deleteButtons = page.getByRole('button', { name: 'Code-Graph löschen' })
    await expect(deleteButtons).toHaveCount(2)
    await expect(deleteButtons.nth(0)).toBeVisible()
    await expect(deleteButtons.nth(1)).toBeVisible()

    const noOverflow = await page.evaluate(() => {
      const el = document.querySelector('.content') ?? document.documentElement
      return el.scrollWidth <= el.clientWidth + 1 && document.documentElement.scrollWidth <= window.innerWidth + 1
    })
    expect(noOverflow).toBe(true)

    // 1. Abbrechen öffnet keinen Graphen und sendet kein DELETE
    await deleteButtons.first().click()
    await expect(page).toHaveURL(/\/code$/)
    const dialog = page.getByRole('dialog')
    await expect(dialog).toBeVisible()
    await expect(dialog).toContainText('Blossom')
    await expect(dialog).toContainText('deploy/code/push-graph.sh')

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/code-delete-dialog-${vp.width}x${vp.height}.png` })
    }

    await dialog.getByRole('button', { name: 'Abbrechen' }).click()
    await expect(dialog).toBeHidden()
    expect(deleted).toEqual([])
    await expect(items).toHaveCount(2)

    // 2. Löschen bestätigt -> Eintrag verschwindet sofort ohne Reload
    await deleteButtons.first().click()
    await expect(dialog).toBeVisible()
    await dialog.getByRole('button', { name: 'Löschen' }).click()
    await expect(dialog).toBeHidden()
    expect(deleted).toEqual([{ id: 'cg-blossom', version: '1' }])
    await expect(items).toHaveCount(1)
    await expect(items.first()).toContainText(xssGraph.name)

    // 3. 409-Konflikt -> Liste neu laden + Hinweis anzeigen, danach klappt Löschen mit neuer Version
    await deleteButtons.first().click()
    await expect(dialog).toBeVisible()
    await expect(dialog.locator('img')).toHaveCount(0)
    await expect(dialog).toContainText(xssGraph.name)
    await dialog.getByRole('button', { name: 'Löschen' }).click()
    await expect(dialog).toBeHidden()

    const conflictBanner = page.locator('.code-graph-conflict')
    await expect(conflictBanner).toBeVisible()
    await expect(conflictBanner).toContainText(xssGraph.name)
    await expect(conflictBanner.locator('img')).toHaveCount(0)
    await expect(items).toHaveCount(1)

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/code-delete-conflict-${vp.width}x${vp.height}.png` })
    }

    // Erneutes Löschen nutzt die nachgeladene Version 4 und leert die Liste
    await deleteButtons.first().click()
    await dialog.getByRole('button', { name: 'Löschen' }).click()
    await expect(dialog).toBeHidden()
    expect(deleted).toEqual([
      { id: 'cg-blossom', version: '1' },
      { id: 'cg-xss', version: '3' },
      { id: 'cg-xss', version: '4' },
    ])
    await expect(page.locator('.empty')).toContainText('deploy/code/push-graph.sh')

    expect(errors).toEqual([])
  })
}

test('android embed mode /code supports deleting a code graph', async ({ page }) => {
  await page.addInitScript(() => {
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-bearer-token',
      open: () => {},
      expired: () => {},
    }
  })

  const deleted: { id: string; version: string | null; auth: string | null }[] = []
  await page.setViewportSize({ width: 390, height: 800 })
  await mockApi(page, {
    onDeleteRequest: (info) => deleted.push(info),
  })

  await page.goto('/code')
  await expect(page.locator('.embedded')).toBeVisible()
  await expect(page.locator('.topbar')).toHaveCount(0)
  await expect(page.locator('.code-graph-item')).toHaveCount(2)

  await page.getByRole('button', { name: 'Code-Graph löschen' }).first().click()
  await expect(page).toHaveURL(/\/code$/)
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  await expect(dialog).toContainText('Blossom')
  await expect(dialog).toContainText('deploy/code/push-graph.sh')

  await dialog.getByRole('button', { name: 'Löschen' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.locator('.code-graph-item')).toHaveCount(1)
  await expect(page.locator('.code-graph-item').first()).toContainText('HelperLib')
  expect(deleted).toEqual([{ id: 'cg-blossom', version: '1', auth: 'Bearer android-bearer-token' }])
})
