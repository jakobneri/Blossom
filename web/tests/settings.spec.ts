import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_VALUES } from '../src/settingsDefaults.ts'

const MOCK_SESSION = {
  user_id: '01950000-0000-7000-8000-000000000001',
  email: 'jakob@example.com',
  name: 'Jakob',
  role: 'owner',
  csrf_token: 'mock-csrf',
  expires_at: 2_000_000_000_000,
}

const MOCK_SCHEMA = {
  sections: [
    { key: 'graph.physics', label: 'Graph: Physik', help: 'Kräfte des Layouts (Web Worker, d3-force-3d).' },
    { key: 'graph.topics', label: 'Graph: Themen-Anordnung', help: 'Wo die Themen-Wolken liegen.' },
    { key: 'graph.nodes', label: 'Graph: Knoten', help: 'Größe, Farbe, Leuchten.' },
    { key: 'graph.shapes', label: 'Graph: Formen', help: '3D-Form je Knotentyp.' },
    { key: 'graph.links', label: 'Graph: Kanten', help: 'Farben je Relation.' },
    { key: 'graph.clouds', label: 'Graph: Wolken', help: 'Nebula-Wolken der Themen.' },
    { key: 'graph.labels', label: 'Graph: Beschriftung', help: 'Schrift und Farben der Themen-Labels.' },
    { key: 'graph.colors', label: 'Graph: Farben', help: 'Themen-Palette und gedämpfte Farbe.' },
    { key: 'graph.interaction', label: 'Graph: Bedienung', help: 'Kamera und Hervorhebung.' },
    { key: 'code.shapes', label: 'Code-Graph: Formen', help: '3D-Form je Symbolart.' },
    { key: 'ui.colors', label: 'Oberfläche: Farben', help: 'Farben der Webapp (CSS-Variablen).' },
    { key: 'ui.font', label: 'Oberfläche: Schrift', help: 'Schriften und Grundgröße.' },
    { key: 'editor', label: 'Editor', help: 'Notiz-Editor.' },
  ],
  fields: [
    {
      key: 'graph.physics.gravity',
      section: 'graph.physics',
      label: 'Schwerkraft (Thema)',
      help: 'Zug jedes Knotens zum Ankerpunkt seines Themas.',
      type: 'number',
      default: 0.06,
      min: 0.0,
      max: 1.0,
      step: 0.01,
    },
    {
      key: 'graph.physics.large_graph_nodes',
      section: 'graph.physics',
      label: 'Großer Graph ab',
      help: 'Ab so vielen Knoten gilt cooling_large.',
      type: 'integer',
      default: 2000,
      min: 100,
      max: 100000,
      step: 1,
    },
    {
      key: 'graph.physics.center',
      section: 'graph.physics',
      label: 'Zentrieren',
      help: 'Schwerpunkt in der Mitte halten.',
      type: 'bool',
      default: true,
    },
    {
      key: 'graph.topics.layout',
      section: 'graph.topics',
      label: 'Anordnung der Wolken',
      help: 'Wie Themen-Wolken zueinander liegen.',
      type: 'choice',
      default: 'connections',
      options: ['connections', 'ring'],
    },
    {
      key: 'graph.topics.spacing',
      section: 'graph.topics',
      label: 'Abstand der Themen',
      help: 'Faktor auf den Abstand der Themen-Ankerpunkte.',
      type: 'number',
      default: 1.0,
      min: 0.1,
      max: 5.0,
      step: 0.05,
    },
    {
      key: 'graph.topics.attraction',
      section: 'graph.topics',
      label: 'Anziehung verbundener Wolken',
      help: 'Wie stark gemeinsame Kanten zwischen Themen die Wolken zusammenziehen.',
      type: 'number',
      default: 1.0,
      min: 0.0,
      max: 3.0,
      step: 0.05,
    },
    {
      key: 'graph.topics.repulsion',
      section: 'graph.topics',
      label: 'Abstoßung der Wolken',
      help: 'Wie stark sich Themen-Wolken gegenseitig abstoßen.',
      type: 'number',
      default: 1.0,
      min: 0.0,
      max: 5.0,
      step: 0.05,
    },
    {
      key: 'graph.topics.iterations',
      section: 'graph.topics',
      label: 'Simulationsschritte (Wolken)',
      help: 'Anzahl der Schritte für das Wolken-Layout.',
      type: 'integer',
      default: 300,
      min: 50,
      max: 1000,
      step: 1,
    },
    {
      key: 'graph.nodes.color',
      section: 'graph.nodes',
      label: 'Knotenfarbe',
      help: 'Grundfarbe der Knoten.',
      type: 'color',
      default: '#fbd3e0',
    },
    {
      key: 'graph.shapes.note',
      section: 'graph.shapes',
      label: 'Notiz',
      help: 'Form von Notizen.',
      type: 'choice',
      default: 'sphere',
      options: ['sphere', 'box', 'tetrahedron', 'octahedron', 'dodecahedron', 'icosahedron', 'cone', 'cylinder', 'torus'],
    },
    {
      key: 'graph.links.opacity',
      section: 'graph.links',
      label: 'Deckkraft',
      help: 'Deckkraft der Kanten.',
      type: 'number',
      default: 0.18,
      min: 0.0,
      max: 1.0,
      step: 0.01,
    },
    {
      key: 'graph.clouds.enabled',
      section: 'graph.clouds',
      label: 'Wolken anzeigen',
      help: 'Themen-Wolken (Nebula) zeichnen.',
      type: 'bool',
      default: true,
    },
    {
      key: 'graph.labels.background',
      section: 'graph.labels',
      label: 'Hintergrund',
      help: 'Farbe der Pill hinter dem Text (mit Alpha).',
      type: 'color',
      default: '#0d0f15e0',
    },
    {
      key: 'graph.colors.topics',
      section: 'graph.colors',
      label: 'Themen-Palette',
      help: 'Farben der Themen-Wolken.',
      type: 'palette',
      default: DEFAULT_VALUES.graph.colors.topics,
      min_items: 1,
      max_items: 32,
    },
    {
      key: 'graph.interaction.focus_ms',
      section: 'graph.interaction',
      label: 'Zoom-Dauer',
      help: 'Dauer der Kamerafahrt in ms.',
      type: 'integer',
      default: 650,
      min: 0,
      max: 5000,
      step: 1,
    },
    {
      key: 'code.shapes.file',
      section: 'code.shapes',
      label: 'Datei',
      help: 'Form von file.',
      type: 'choice',
      default: 'box',
      options: ['sphere', 'box', 'tetrahedron', 'octahedron', 'dodecahedron', 'icosahedron', 'cone', 'cylinder', 'torus'],
    },
    {
      key: 'ui.colors.accent',
      section: 'ui.colors',
      label: 'Akzent',
      help: 'Akzentfarbe (Knöpfe, Links). CSS `--pink`.',
      type: 'color',
      default: '#f28db2',
    },
    {
      key: 'ui.font.family',
      section: 'ui.font',
      label: 'Schrift',
      help: 'CSS-Schriftfamilie der Oberfläche.',
      type: 'text',
      default: DEFAULT_VALUES.ui.font.family,
      max_len: 200,
    },
    {
      key: 'editor.autosave_ms',
      section: 'editor',
      label: 'Autosave-Verzögerung',
      help: 'Wartezeit nach dem Tippen bis zum Speichern in ms.',
      type: 'integer',
      default: 800,
      min: 200,
      max: 10000,
      step: 1,
    },
  ],
}

const SCREENSHOT_DIR = process.env.BLOSSOM_SCREENSHOT_DIR

const MOCK_PREVIEW_GRAPH = {
  nodes: [
    { id: 'n1', kind: 'note', label: 'Architektur', detail: 'Projekte/Blossom.md', degree: 2, cluster: 0 },
    { id: 'n2', kind: 'entity', label: 'Blossom', detail: 'Projekt', degree: 3, cluster: 0 },
    { id: 'n3', kind: 'note', label: 'Roadmap', detail: 'Projekte/Roadmap.md', degree: 1, cluster: 0 },
    { id: 'n4', kind: 'code', label: 'Blossom', detail: '6 Symbole', degree: 1, cluster: 0 },
    { id: 'n5', kind: 'knowledge', label: 'SQLite WAL', detail: 'fact', degree: 1, cluster: 1 },
  ],
  edges: [
    { src: 'n1', dst: 'n2', relation: 'mentions', weight: 1.0 },
    { src: 'n3', dst: 'n2', relation: 'mentions', weight: 1.0 },
    { src: 'n4', dst: 'n2', relation: 'about', weight: 1.0 },
    { src: 'n5', dst: 'n2', relation: 'links_to', weight: 0.8 },
  ],
  truncated: false,
  clusters: [
    { id: 0, size: 4, label: 'Blossom', center: true },
    { id: 1, size: 1, label: 'Technik', center: false },
  ],
}

async function waitForGraphSettled(page: Page, selector = '.graph-canvas canvas') {
  await expect(page.locator(selector)).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 15_000 })
  await page.waitForTimeout(900)
}

function setNested(root: Record<string, unknown>, key: string, value: unknown) {
  const parts = key.split('.')
  let cur = root
  for (let i = 0; i < parts.length - 1; i++) {
    cur = cur[parts[i]] as Record<string, unknown>
  }
  cur[parts[parts.length - 1]] = value
}

function createSettingsMock() {
  let version = 1
  let values = structuredClone(DEFAULT_VALUES)
  let changed: string[] = []
  let warnings: string[] = ['legacy.key: unknown key']
  let toml = '# Blossom-Einstellungen\n'
  let nextConflict = false
  let nextInvalid: string | null = null
  const patches: Record<string, unknown>[] = []

  const snapshot = () => ({
    toml,
    version,
    updated_at: 1_700_000_000_000,
    values: structuredClone(values),
    changed: [...changed],
    warnings: [...warnings],
  })

  return {
    patches,
    setValues: (mutator: (v: typeof values) => void) => {
      mutator(values)
      version += 1
    },
    triggerConflictOnce: () => {
      nextConflict = true
    },
    triggerInvalidOnce: (msg: string) => {
      nextInvalid = msg
    },
    bumpRemoteAccent: (color: string) => {
      version += 1
      values.ui.colors.accent = color
      if (!changed.includes('ui.colors.accent')) changed.push('ui.colors.accent')
      toml = `[ui.colors]\naccent = "${color}"\n`
    },
    install: async (page: Page) => {
      await page.route('**/api/v1/**', async (route) => {
        const req = route.request()
        const path = new URL(req.url()).pathname
        if (path === '/api/v1/session') return route.fulfill({ json: MOCK_SESSION })
        if (path === '/api/v1/folders') return route.fulfill({ json: [] })
        if (path === '/api/v1/folders/list') {
          return route.fulfill({ json: { path: '', folders: [], notes: [] } })
        }
        if (path === '/api/v1/health') {
          return route.fulfill({
            json: { status: 'ok', version: '0.1.0', uptime_secs: 120, embed_model: 'disabled', database: { ok: true } },
          })
        }
        if (path === '/api/v1/workspaces') return route.fulfill({ json: [] })
        if (path === '/api/v1/clients') return route.fulfill({ json: [] })
        if (path === '/api/v1/entities/suggestions') return route.fulfill({ json: [] })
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
        if (path === '/api/v1/audit') return route.fulfill({ json: [] })
        if (path === '/api/v1/notes/note-1' && req.method() === 'GET') {
          return route.fulfill({
            json: {
              id: 'note-1',
              path: 'Inbox/Test.md',
              title: 'Testnotiz',
              body_md: 'Erste Zeile im Editor',
              tags: [],
              source: 'web',
              created_at: 1_700_000_000_000,
              updated_at: 1_700_000_000_000,
              version: 1,
            },
          })
        }
        if (path === '/api/v1/notes/note-1' && req.method() === 'PATCH') {
          const patch = JSON.parse(req.postData() ?? '{}')
          patches.push({ __notePatch: patch })
          return route.fulfill({
            json: {
              id: 'note-1',
              path: 'Inbox/Test.md',
              title: 'Testnotiz',
              body_md: patch.body_md ?? 'Erste Zeile im Editor',
              tags: [],
              source: 'web',
              created_at: 1_700_000_000_000,
              updated_at: 1_700_000_000_000,
              version: 2,
            },
          })
        }
        if (path === '/api/v1/notes/note-1/revisions') return route.fulfill({ json: [] })
        if (path === '/api/v1/notes/note-1/suggestions') {
          return route.fulfill({ json: { based_on: 0, tags: [], folder: null, links: [] } })
        }
        if (path === '/api/v1/graph') return route.fulfill({ json: MOCK_PREVIEW_GRAPH })
        if (path === '/api/v1/settings/schema') return route.fulfill({ json: MOCK_SCHEMA })
        if (path === '/api/v1/settings' && req.method() === 'GET') {
          return route.fulfill({ json: snapshot() })
        }
        if (path === '/api/v1/settings' && req.method() === 'PATCH') {
          const body = JSON.parse(req.postData() ?? '{}') as {
            version?: number
            set?: Record<string, unknown>
            reset?: string[]
            toml?: string
          }
          patches.push(body)

          if (nextConflict) {
            nextConflict = false
            version += 1
            return route.fulfill({
              status: 409,
              json: { error: 'conflict', message: 'stale version', current_version: version },
            })
          }
          if (nextInvalid) {
            const message = nextInvalid
            nextInvalid = null
            return route.fulfill({
              status: 422,
              json: { error: 'validation', message },
            })
          }
          if (body.toml !== undefined) {
            if (body.toml.includes('bad_key')) {
              return route.fulfill({
                status: 422,
                json: { error: 'validation', message: 'bad_key: unknown key' },
              })
            }
            toml = body.toml
            warnings = []
            version += 1
            return route.fulfill({ json: snapshot() })
          }
          for (const r of body.reset ?? []) {
            if (r === '*') {
              values = structuredClone(DEFAULT_VALUES)
              changed = []
              toml = '# Blossom-Einstellungen\n'
            } else {
              changed = changed.filter((k) => k !== r && !k.startsWith(`${r}.`))
              for (const f of MOCK_SCHEMA.fields) {
                if (f.key === r || f.key.startsWith(`${r}.`)) {
                  setNested(values as unknown as Record<string, unknown>, f.key, structuredClone(f.default))
                }
              }
            }
          }
          for (const [k, v] of Object.entries(body.set ?? {})) {
            setNested(values as unknown as Record<string, unknown>, k, v)
            if (!changed.includes(k)) changed.push(k)
          }
          version += 1
          return route.fulfill({ json: snapshot() })
        }
        return route.fulfill({ status: 404, json: { error: 'not_found', message: path } })
      })
    },
  }
}

test('settings page renders all schema sections, debounces PATCH, handles 409/422, reset, live-reload and toml tab', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createSettingsMock()
  await mock.install(page)

  await page.goto('/settings')

  // Alle 13 Sektionen aus dem Schema werden gerendert.
  const sections = page.locator('.settings-section')
  await expect(sections).toHaveCount(MOCK_SCHEMA.sections.length)
  await expect(page.locator('.settings-section-info strong')).toHaveText(
    MOCK_SCHEMA.sections.map((s) => s.label),
  )

  // Warnung aus gespeicherter Datei wird angezeigt.
  await expect(page.locator('.appearance-card')).toContainText('legacy.key: unknown key')

  // Vorschau-Graph ist gerendert.
  await expect(page.locator('.preview-stage canvas')).toBeVisible({ timeout: 15_000 })

  // Neue Regler für Wolken-Physik erscheinen in graph.topics.
  await expect(page.locator('.setting-row[data-key="graph.topics.layout"] select')).toHaveValue('connections')
  await expect(page.locator('.setting-row[data-key="graph.topics.attraction"] input[type="number"]')).toHaveValue('1')
  await expect(page.locator('.setting-row[data-key="graph.topics.repulsion"] input[type="number"]')).toHaveValue('1')
  await expect(page.locator('.setting-row[data-key="graph.topics.iterations"] input[type="number"]')).toHaveValue('300')

  // 1. Regler ändert Wert -> nach 500 ms geht PATCH mit set und version raus.
  const gravityRow = page.locator('.setting-row[data-key="graph.physics.gravity"]')
  const gravityNum = gravityRow.locator('input[type="number"]')
  await gravityNum.fill('0.14')
  await expect
    .poll(() => mock.patches.length, { timeout: 3000 })
    .toBe(1)
  expect(mock.patches[0]).toEqual({
    version: 1,
    set: { 'graph.physics.gravity': 0.14 },
  })
  await expect(gravityRow.getByRole('button', { name: /Standard/ })).toBeVisible()

  // 2. 409 Konflikt -> lädt neu und sendet PATCH erneut mit aktueller Version.
  mock.triggerConflictOnce()
  await gravityNum.fill('0.2')
  await expect
    .poll(() => mock.patches.length, { timeout: 3000 })
    .toBe(3)
  expect(mock.patches[1]).toEqual({ version: 2, set: { 'graph.physics.gravity': 0.2 } })
  expect(mock.patches[2]).toEqual({ version: 3, set: { 'graph.physics.gravity': 0.2 } })

  // 3. 422 Validierungsfehler -> zeigt Meldung an Feld + Banner und nimmt Vorschau zurück.
  mock.triggerInvalidOnce('graph.physics.gravity: 5 out of range 0..=1')
  await gravityNum.fill('5')
  await expect(page.locator('.appearance-body .banner.warn')).toContainText('out of range')
  await expect(gravityRow.locator('.error')).toContainText('out of range')
  await expect(gravityNum).toHaveValue('0.2')

  // 4. „↺ Standard“ schickt reset.
  await gravityRow.getByRole('button', { name: /Standard/ }).click()
  await expect
    .poll(() => mock.patches.length, { timeout: 3000 })
    .toBe(5)
  expect(mock.patches[4]).toEqual({ version: 4, reset: ['graph.physics.gravity'] })
  await expect(gravityNum).toHaveValue('0.06')

  // 5. Suchfeld filtert Felder und zeigt Alpha-Regler bei #rrggbbaa sowie ui.colors CSS-Variable.
  const filterInput = page.getByLabel('Einstellungen filtern')
  await filterInput.fill('Alpha')
  await expect(page.locator('.setting-row[data-key="graph.labels.background"]')).toBeVisible()
  await expect(
    page.locator('.setting-row[data-key="graph.labels.background"] input[type="range"]'),
  ).toBeVisible()

  await filterInput.fill('Akzent')
  const accentRow = page.locator('.setting-row[data-key="ui.colors.accent"]')
  await accentRow.locator('input[type="text"]').fill('#44ccaa')
  await expect
    .poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--pink').trim()))
    .toBe('#44ccaa')
  await expect.poll(() => mock.patches.length, { timeout: 3000 }).toBe(6)

  // 6. Live-Reload bei focus ohne Polling.
  mock.bumpRemoteAccent('#ff5599')
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect
    .poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--pink').trim()))
    .toBe('#ff5599')

  // 7. Datei-Reiter (blossom.toml) lädt und speichert TOML.
  await page.getByRole('tab', { name: 'Datei (blossom.toml)' }).click()
  await expect(page.locator('.toml-editor .cm-content')).toContainText('#ff5599')
  await page.locator('.toml-tab').getByRole('button', { name: 'Speichern' }).click()
  await expect
    .poll(() => mock.patches.length, { timeout: 3000 })
    .toBe(7)
  expect(mock.patches[6]).toMatchObject({ version: 7 })
  expect(typeof mock.patches[6].toml).toBe('string')
  await expect(page.locator('.toml-tab .ok')).toHaveText('Gespeichert.')
})

for (const vp of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'mobile', width: 390, height: 800 },
]) {
  test(`screenshots and graph appearance presets (${vp.name} ${vp.width}x${vp.height})`, async ({ page }) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text())
    })

    await page.setViewportSize({ width: vp.width, height: vp.height })
    const mock = createSettingsMock()
    await mock.install(page)

    // 1. Einstellungsseite (Regler + Vorschau-Graph) und Datei-Reiter
    await page.goto('/settings')
    await expect(page.locator('.preview-stage canvas')).toBeVisible({ timeout: 15_000 })
    await expect(page.locator('.appearance-preview button', { hasText: 'Layout neu berechnen' })).toBeVisible({
      timeout: 15_000,
    })
    await page.waitForTimeout(900)
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/settings-controls-${vp.width}x${vp.height}.png` })
    }

    await page.getByRole('tab', { name: 'Datei (blossom.toml)' }).click()
    await expect(page.locator('.toml-editor .cm-content')).toBeVisible()
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/settings-toml-${vp.width}x${vp.height}.png` })
    }

    // 2. Hauptgraph mit Standardwerten
    await page.goto('/graph')
    await waitForGraphSettled(page)
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/graph-default-${vp.width}x${vp.height}.png` })
    }

    // 3. Hauptgraph mit veränderten Werten (repulsion = 120, neue Palette, Formen = torus)
    mock.setValues((v) => {
      v.graph.physics.repulsion = 120
      v.graph.colors.topics = ['#00ffaa', '#ff3366', '#ffee00']
      v.graph.shapes.note = 'torus'
      v.graph.shapes.knowledge = 'torus'
      v.graph.shapes.entity = 'torus'
      v.graph.shapes.code = 'torus'
      v.graph.nodes.size_base = 2.4
    })
    await page.evaluate(() => window.dispatchEvent(new Event('focus')))
    await page.waitForTimeout(1200)
    await waitForGraphSettled(page)
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/graph-custom-${vp.width}x${vp.height}.png` })
    }

    expect(errors).toEqual([])
  })
}

test('editor settings and android embed visibilitychange live-reload', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const mock = createSettingsMock()
  mock.setValues((v) => {
    v.editor.font_size = 21
    v.editor.line_wrap = false
    v.editor.autosave_ms = 220
  })
  await mock.install(page)

  // Editor-Einstellungen: Schriftgröße 21px, kein lineWrapping, autosave_ms = 220
  await page.goto('/n/note-1')
  const cm = page.locator('.editor .cm-editor')
  await expect(cm).toBeVisible()
  await expect(cm).toHaveCSS('font-size', '21px')
  await expect(page.locator('.editor .cm-lineWrapping')).toHaveCount(0)

  await page.locator('.editor .cm-content').click()
  await page.keyboard.type(' hallo')
  await expect
    .poll(() => mock.patches.some((p) => '__notePatch' in p), { timeout: 2000 })
    .toBe(true)

  // Android-Embed-Modus: Live-Reload bei visibilitychange
  await page.addInitScript(() => {
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-bearer-token',
      open: () => {},
      expired: () => {},
    }
  })
  await page.goto('/graph')
  await expect(page.locator('.embedded')).toBeVisible()
  await waitForGraphSettled(page)

  mock.bumpRemoteAccent('#11ee99')
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
  await expect
    .poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--pink').trim()))
    .toBe('#11ee99')
})

test('android embed shows only the appearance settings under /settings', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  const mock = createSettingsMock()
  await mock.install(page)
  await page.addInitScript(() => {
    ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
      token: () => 'android-bearer-token',
      open: () => {},
      expired: () => {},
    }
  })
  await page.goto('/settings')
  await expect(page.locator('.embedded .settings-section').first()).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.embedded .settings-section')).toHaveCount(MOCK_SCHEMA.sections.length)
  const gravityNum = page.locator('.setting-row[data-key="graph.physics.gravity"] input[type="number"]')
  await gravityNum.fill('0.3')
  await expect.poll(() => mock.patches.length, { timeout: 3000 }).toBe(1)
})

const MOCK_MULTI_CLUSTER_GRAPH = (() => {
  const clusters = [
    { id: 0, size: 5, label: 'Jakob', center: true },
    { id: 1, size: 6, label: 'Blossom', center: false },
    { id: 2, size: 5, label: 'Rust', center: false },
    { id: 3, size: 5, label: 'MCP', center: false },
    { id: 4, size: 5, label: 'Musik', center: false },
    { id: 5, size: 5, label: 'Reisen', center: false },
  ]
  const nodes: { id: string; kind: string; label: string; degree: number; cluster: number }[] = [
    { id: 'root-jakob', kind: 'entity', label: 'Jakob', degree: 4, cluster: 0 },
  ]
  const edges: { src: string; dst: string; relation: string; weight: number }[] = []
  for (const c of clusters) {
    const start = c.id === 0 ? 1 : 0
    for (let i = start; i < c.size; i++) {
      const id = `c${c.id}-n${i}`
      nodes.push({ id, kind: i === 0 ? 'entity' : 'note', label: `${c.label} ${i}`, degree: 2, cluster: c.id })
      const prev = i === 0 ? null : c.id === 0 && i === 1 ? 'root-jakob' : `c${c.id}-n${i - 1}`
      if (prev) edges.push({ src: prev, dst: id, relation: 'similar', weight: 0.9 })
    }
  }
  // Stark verbundene Projekt-Themen (Blossom <-> Rust <-> MCP), plus Verbindung zu Jakob.
  for (let i = 0; i < 4; i++) {
    edges.push({ src: `c1-n${i}`, dst: `c2-n${i}`, relation: 'links_to', weight: 1.0 })
    edges.push({ src: `c1-n${i}`, dst: `c3-n${i}`, relation: 'mentions', weight: 1.0 })
  }
  edges.push({ src: 'c2-n0', dst: 'c3-n0', relation: 'links_to', weight: 0.9 })
  edges.push({ src: 'root-jakob', dst: 'c1-n0', relation: 'mentions', weight: 1.0 })
  return { nodes, edges, truncated: false, clusters, root: 'root-jakob' }
})()

for (const vp of [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'mobile', width: 390, height: 800 },
]) {
  test(`cloud layout connections vs ring (${vp.name} ${vp.width}x${vp.height})`, async ({ page }) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text())
    })

    await page.setViewportSize({ width: vp.width, height: vp.height })
    const mock = createSettingsMock()
    await mock.install(page)
    await page.route('**/api/v1/graph**', (route) => route.fulfill({ json: MOCK_MULTI_CLUSTER_GRAPH }))

    await page.goto('/graph')
    await waitForGraphSettled(page)
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/cloud-connections-${vp.width}x${vp.height}.png` })
    }

    mock.setValues((v) => {
      v.graph.topics.layout = 'ring'
    })
    await page.evaluate(() => window.dispatchEvent(new Event('focus')))
    await page.waitForTimeout(1000)
    await waitForGraphSettled(page)
    if (SCREENSHOT_DIR) {
      await page.screenshot({ path: `${SCREENSHOT_DIR}/cloud-ring-${vp.width}x${vp.height}.png` })
    }

    expect(errors).toEqual([])
  })
}
