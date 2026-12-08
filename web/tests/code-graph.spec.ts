import { expect, test, type Page } from '@playwright/test'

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
      updated_at: 1_700_000_000_000,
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
    created_at: 1_700_000_000_000,
    updated_at: 1_700_000_000_000,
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

async function mockApi(page: Page) {
  await page.route('**/api/v1/**', async (route) => {
    const url = new URL(route.request().url())
    const path = url.pathname
    if (path === '/api/v1/session') {
      return route.fulfill({ json: MOCK_SESSION })
    }
    if (path === '/api/v1/folders') {
      return route.fulfill({ json: [{ path: '', notes: 2, notes_total: 2 }] })
    }
    if (path === '/api/v1/graph') {
      return route.fulfill({ json: MOCK_MAIN_GRAPH })
    }
    if (path === '/api/v1/code-graphs/cg-blossom/graph') {
      return route.fulfill({ json: MOCK_CODE_GRAPH })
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
      if (msg.type() === 'error') errors.push(msg.text())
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

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/main-graph-code-node-${vp.width}x${vp.height}.png` })
    }

    await mainCard.getByRole('button', { name: 'Code-Graph öffnen' }).click()
    await expect(page).toHaveURL(/\/code\/cg-blossom$/)
    await expect(page.locator('.graph-back')).toBeVisible()
    await expect(page.locator('.graph-title')).toContainText('Blossom')
    await expect(page.locator('.graph-title')).toContainText('a1b2c3d')

    await waitForGraphSettled(page)
    await clickNode(page, 'src/service.rs::import_code_graph')

    const codeCard = page.locator('.graph-card')
    await expect(codeCard).toBeVisible()
    await expect(codeCard.locator('.kind-function')).toHaveText('Funktion')
    await expect(codeCard.locator('strong')).toHaveText('import_code_graph')
    await expect(codeCard.locator('.graph-loc')).toHaveText('src/service.rs:L42-L88')
    await expect(codeCard).toContainText('EXTRACTED')
    await expect(codeCard).toContainText('INFERRED')

    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/code-graph-symbol-${vp.width}x${vp.height}.png` })
    }

    expect(errors).toEqual([])
  })
}

test('android embed mode navigates between /graph and /code/{id} inside webview', async ({ page }) => {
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

  await clickNode(page, 'src/service.rs::import_code_graph')
  await expect(page.locator('.graph-card .graph-loc')).toHaveText('src/service.rs:L42-L88')

  await page.locator('.graph-back').click()
  await expect(page).toHaveURL(/\/graph$/)

  const opened = await page.evaluate(() => (window as unknown as { __opened: unknown[] }).__opened)
  expect(opened).toEqual([])
})
