import { signInWithPasskey } from './webauthn.ts'
// REST-Client für /api/v1 (Spec §10). Auth per Session-Cookie, CSRF-Token bei Schreibzugriffen;
import { getDateLocale, t, translate, type Locale } from './i18n.tsx'

export type Id = string
export type Ts = number
export type Source = 'web' | 'android' | 'agent' | 'import'
export type NodeKind = 'note' | 'knowledge' | 'entity' | 'tag' | 'code'
export type CodeSymbolKind = 'file' | 'class' | 'struct' | 'function' | 'method' | 'docs' | 'other'
export type CodeConfidence = 'EXTRACTED' | 'INFERRED' | 'AMBIGUOUS'
export type KnowledgeKind = 'fact' | 'preference' | 'reference' | 'summary'

export interface Session {
  user_id: Id
  email: string
  name?: string | null
  role: string
  csrf_token: string
  expires_at: Ts
}

export interface NoteSummary {
  id: Id
  path: string
  title: string
  tags: string[]
  source: Source
  updated_at: Ts
  version: number
  deleted_at?: Ts | null
}

export interface Note extends NoteSummary {
  body_md: string
  created_at: Ts
  created_by?: Id | null
}

export interface FolderEntry {
  path: string
  notes: number
  notes_total: number
}

export interface FolderListing {
  path: string
  folders: FolderEntry[]
  notes: NoteSummary[]
}

export interface FolderOpResult {
  path: string
  notes: number
}

export interface KnowledgeRef {
  id: Id
  preview: string
}

export interface Knowledge {
  id: Id
  kind: KnowledgeKind
  content: string
  scope?: string | null
  source_ref?: string | null
  confidence?: number | null
  created_by?: Id | null
  created_at: Ts
  updated_at: Ts
  valid_from?: Ts | null
  valid_to?: Ts | null
  deleted_at?: Ts | null
  version: number
  supersedes?: KnowledgeRef | null
  superseded_by?: KnowledgeRef | null
}

export function isKnowledgeExpired(k: Pick<Knowledge, 'valid_to'>, nowMs = Date.now()): boolean {
  return k.valid_to != null && k.valid_to <= nowMs
}

export interface SearchHit {
  id: Id
  kind: NodeKind
  title: string
  path?: string | null
  snippet: string
  score: number
  source?: Source | null
}

export interface Entity {
  id: Id
  name: string
  type: string
  aliases: string[]
  summary?: string | null
  version: number
}

export interface NodeRef {
  id: Id
  kind: NodeKind
  label: string
}

export interface EntityDetail {
  entity: Entity
  notes: NodeRef[]
  knowledge: Knowledge[]
  relations: { direction: string; relation: string; node: NodeRef }[]
}

export interface GraphNode {
  id: Id
  kind: NodeKind
  label: string
  detail?: string | null
  updated_at?: Ts | null
  degree: number
  cluster?: number | null
  /** Themen-Pfad von oben nach unten (nur bei Unterthemen, ADR 0017). */
  topic_path?: number[]
  expired?: boolean
}

export interface GraphEdge {
  src: Id
  dst: Id
  relation: string
  weight: number
}

export interface Graph {
  nodes: GraphNode[]
  edges: GraphEdge[]
  truncated: boolean
  clusters: {
    id: number
    size: number
    label: string
    center?: boolean
    /** Oberthema (ADR 0017). */
    parent?: number | null
    level?: number
    children_count?: number
  }[]
  /** Root-Knoten: liegt fest in der Mitte (ADR 0014). */
  root?: Id | null
}

export interface CodeGraphSummary {
  id: Id
  name: string
  repo_url?: string | null
  built_at_commit?: string | null
  graphify_version?: string | null
  entity_id?: Id | null
  node_count: number
  edge_count: number
  version: number
  created_at: Ts
  updated_at: Ts
  deleted_at?: Ts | null
}

export interface CodeGraphNode {
  id: string
  kind: CodeSymbolKind
  label: string
  source_file?: string | null
  source_location?: string | null
  degree: number
  cluster?: number | null
}

export interface CodeGraphEdge {
  src: string
  dst: string
  relation: string
  confidence: CodeConfidence
  weight: number
}

export interface CodeGraphView {
  graph: CodeGraphSummary
  nodes: CodeGraphNode[]
  edges: CodeGraphEdge[]
  truncated: boolean
  clusters: { id: number; size: number; label: string; center?: boolean }[]
}

export interface CodeSymbolHit {
  graph_id: Id
  graph_name: string
  key: string
  label: string
  kind: CodeSymbolKind
  source_file?: string | null
  source_location?: string | null
  degree: number
}

export function getSymbolLabel(kind: CodeSymbolKind, locale?: Locale): string {
  const key = `symbol.${kind}` as const
  return locale ? translate(locale, key) : t(key)
}

export const SYMBOL_LABELS: Record<CodeSymbolKind, string> = {
  file: 'Datei',
  class: 'Klasse',
  struct: 'Struct',
  function: 'Funktion',
  method: 'Methode',
  docs: 'Doku',
  other: 'Symbol',
}

export function formatSymbolLocation(s: { source_file?: string | null; source_location?: string | null }): string {
  return [s.source_file, s.source_location].filter(Boolean).join(':')
}

export interface Revision<T> {
  version: number
  ts: Ts
  client_id?: Id | null
  snapshot: T
}

export interface Client {
  id: Id
  name: string
  kind: 'web' | 'android' | 'agent'
  scopes: string[]
  created_at: Ts
  last_seen?: Ts | null
}

export interface AuditEntry {
  seq: number
  ts: Ts
  client_id?: Id | null
  action: string
  target: string
}

export type ShapeOption =
  | 'sphere'
  | 'box'
  | 'tetrahedron'
  | 'octahedron'
  | 'dodecahedron'
  | 'icosahedron'
  | 'cone'
  | 'cylinder'
  | 'torus'

export type TopicLayoutOption = 'connections' | 'ring'

export interface SettingsValues {
  graph: {
    physics: {
      gravity: number
      gravity_unclustered: number
      center: boolean
      repulsion: number
      repulsion_max_distance: number
      repulsion_theta: number
      link_distance: number
      link_distance_weak: number
      elasticity: number
      elasticity_weight: number
      cross_link_distance: number
      cross_link_elasticity: number
      cluster_cohesion: number
      damping: number
      cooling: number
      cooling_large: number
      large_graph_nodes: number
    }
    topics: {
      layout: TopicLayoutOption
      spacing: number
      attraction: number
      repulsion: number
      iterations: number
      cloud_size_base: number
      cloud_size_per_node: number
      stretch_x: number
      stretch_y: number
      ring_max: number
      root: string
    }
    nodes: {
      size_base: number
      size_per_degree: number
      color: string
      color_selected: string
      opacity: number
      opacity_highlight: number
      opacity_dim: number
      glow: number
      glow_highlight: number
      glow_dim: number
      scale_selected: number
      scale_highlight: number
      scale_dim: number
    }
    shapes: {
      note: ShapeOption
      knowledge: ShapeOption
      entity: ShapeOption
      tag: ShapeOption
      code: ShapeOption
    }
    links: {
      color_links_to: string
      color_mentions: string
      color_similar: string
      color_tagged: string
      color_about: string
      color_other: string
      opacity: number
      opacity_large: number
      width: number
      highlight_color: string
      highlight_opacity: number
      highlight_width: number
    }
    clouds: {
      enabled: boolean
      max_puffs: number
      puff_size: number
      puff_opacity: number
      puff_opacity_dim: number
      threads: boolean
      thread_opacity: number
    }
    labels: {
      enabled: boolean
      font: string
      font_weight: number
      max_px: number
      text_color: string
      background: string
    }
    colors: {
      topics: string[]
      muted: string
      background: string
    }
    interaction: {
      focus_ms: number
      fit_ms: number
      focus_distance_min: number
      focus_distance_max: number
      highlight_depth: number
      highlight_similar: number
      hub_limit: number
      max_nodes: number
      max_nodes_mobile: number
    }
  }
  code: {
    shapes: {
      file: ShapeOption
      class: ShapeOption
      function: ShapeOption
      other: ShapeOption
    }
  }
  ui: {
    colors: {
      accent: string
      accent_soft: string
      background: string
      surface: string
      surface_2: string
      line: string
      text: string
      muted: string
      danger: string
      warn: string
      ok: string
    }
    font: {
      family: string
      size: number
      mono: string
    }
  }
  editor: {
    font_size: number
    line_wrap: boolean
    autosave_ms: number
  }
}

export type SettingsFieldType = 'number' | 'integer' | 'bool' | 'color' | 'palette' | 'choice' | 'text'

export interface SettingsSchemaSection {
  key: string
  label: string
  help: string
}

export interface SettingsSchemaField {
  key: string
  section: string
  label: string
  help: string
  type: SettingsFieldType
  default: unknown
  min?: number
  max?: number
  step?: number
  options?: string[]
  min_items?: number
  max_items?: number
  max_len?: number
}

export interface SettingsSchema {
  sections: SettingsSchemaSection[]
  fields: SettingsSchemaField[]
}

export interface SettingsResponse {
  toml: string
  version: number
  updated_at?: Ts | null
  values: SettingsValues
  changed: string[]
  warnings: string[]
}

export interface SettingsPatch {
  version?: number
  set?: Record<string, unknown>
  reset?: string[]
  toml?: string
}

export interface Health {
  status: 'ok' | 'degraded'
  version: string
  uptime_secs: number
  rss_bytes?: number | null
  embed_model: 'disabled' | 'unloaded' | 'loaded' | 'failed'
  embedded_chunks?: [number, number] | null
  database: { ok: boolean; schema_version?: number | null }
}

export interface MergeSuggestion {
  a: Entity
  b: Entity
  score: number
  reason: string
}

export interface MaintenanceList<T> {
  items: T[]
  total: number
}

export interface DuplicatePair {
  a: Knowledge
  b: Knowledge
  similarity: number
}

export interface ConflictPair {
  a: Knowledge
  b: Knowledge
  similarity: number
  shared_entities: string[]
}

export interface MaintenanceReport {
  possible_duplicates: MaintenanceList<DuplicatePair>
  possible_conflicts: MaintenanceList<ConflictPair>
  expired: MaintenanceList<Knowledge>
  orphan_entities: MaintenanceList<Entity>
  merge_suggestions?: MaintenanceList<MergeSuggestion>
}

export interface NoteSuggestions {
  based_on: number
  tags: { tag: string; score: number; notes: number }[]
  folder?: { path: string; score: number; notes: number } | null
  links: { id: Id; title: string; path: string; similarity: number }[]
}

export interface Timing {
  name: string
  count: number
  errors: number
  p50_ms: number
  p95_ms: number
  max_ms: number
}

export interface Stats {
  days: number
  since: Ts
  generated_at: Ts
  enabled: boolean
  overview: { requests: number; errors: number; mcp_calls: number; searches: number; p50_ms: number; p95_ms: number }
  timeline: { ts: Ts; requests: number; errors: number; mcp_calls: number; searches: number; p95_ms: number }[]
  endpoints: Timing[]
  tools: Timing[]
  search: {
    count: number
    avg_query_chars: number
    avg_hits: number
    zero_hit_rate: number
    with_vectors: number
    vector_help_rate: number
    p50_ms: number
    p95_ms: number
    recent: { ts: Ts; text: string; hits: number; vector_hits: number; ms: number; client: string }[]
    top: { text: string; count: number }[]
    zero_hits: { text: string; count: number }[]
  }
  embed: {
    state: string
    loads: number
    load_failures: number
    avg_load_ms: number
    unloads: number
    max_rss_bytes?: number | null
    last_unload_rss_bytes?: number | null
    batches: number
    chunks: number
    embed_ms_total: number
    ms_per_chunk: number
    coverage?: [number, number] | null
    duplicate_checks: number
    duplicates_prevented: number
    duplicates_by_embedding: number
  }
  clients: { client_id?: Id | null; name: string; requests: number; mcp_calls: number; searches: number; errors: number; last_seen?: Ts | null }[]
  growth: { notes: number; knowledge: number; entities: number; edges: number; per_day: { day: Ts; notes: number; knowledge: number }[] }
  history: { day: Ts; requests: number; errors: number }[]
}

export type WorkspaceRole = 'guest' | 'member' | 'admin' | 'owner'

export interface Workspace {
  id: Id
  kind: 'personal' | 'team'
  name: string
  slug: string
  role: WorkspaceRole
}

export interface WorkspaceMember {
  user_id: Id
  email: string
  name?: string | null
  role: WorkspaceRole
}

export interface InvitePreview {
  workspace_name: string
  role: WorkspaceRole
  email: string | null
  signup_allowed: boolean
}

export class ApiError extends Error {
  readonly status: number
  readonly code: string
  readonly currentVersion?: number | null

  constructor(status: number, code: string, message: string, currentVersion?: number | null) {
    super(message)
    this.status = status
    this.code = code
    this.currentVersion = currentVersion
  }
}

let csrf = ''

export function setCsrf(token: string) {
  csrf = token
}

let workspaceId: string | null = null
let workspaceReadOnly = false

/** Aktiver Team-Workspace (null = persönlich). Nur Inhalts-Endpunkte bekommen X-Workspace (ADR 0021). */
export function setWorkspace(id: string | null, readOnly = false) {
  workspaceId = id
  workspaceReadOnly = readOnly
}

const WORKSPACE_SCOPED = /^\/(notes|folders|knowledge|graph|search|code-graphs|entities|maintenance|import)(\/|$)/

/** Setzt X-Workspace für Inhalts-Endpunkte; Gäste bekommen Schreibzugriffe schon hier abgelehnt. */
function applyWorkspace(headers: Record<string, string>, path: string, method: string) {
  if (!workspaceId || !WORKSPACE_SCOPED.test(path)) return
  if (workspaceReadOnly && method !== 'GET') throw new ApiError(403, 'guest_read_only', t('ws.guestReadOnly'))
  headers['X-Workspace'] = workspaceId
}

type Query = Record<string, string | number | boolean | undefined | null>

function url(path: string, query?: Query) {
  const params = new URLSearchParams()
  for (const [k, v] of Object.entries(query ?? {})) {
    if (v !== undefined && v !== null && v !== '') params.set(k, String(v))
  }
  const qs = params.toString()
  return `/api/v1${path}${qs ? `?${qs}` : ''}`
}

/** Wird bei 401 aufgerufen (Session abgelaufen). */
export const onUnauthorized = new EventTarget()

async function request<T>(method: string, path: string, body?: unknown, query?: Query): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  if (method !== 'GET' && csrf) headers['X-CSRF-Token'] = csrf
  applyWorkspace(headers, path, method)
  const res = await fetch(url(path, query), {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: 'same-origin',
  })
  if (res.status === 204) return undefined as T
  const data = await res.json().catch(() => ({}))
  if (!res.ok) {
    if (res.status === 401 && path !== '/session') onUnauthorized.dispatchEvent(new Event('401'))
    throw new ApiError(
      res.status,
      data.error ?? 'error',
      data.message ?? res.statusText,
      data.current_version,
    )
  }
  return data as T
}

const enc = encodeURIComponent

export interface BackupStatus {
  restic: boolean
  rclone: boolean
  drive_available: boolean
  drive_connected: boolean
  drive_account?: string | null
  password_set: boolean
  running: boolean
  repository: string
  last?: { at: Ts; ok: boolean; message: string; last_ok_at?: Ts | null; reconnect?: boolean } | null
}

export interface UpdateStatus {
  current: string
  check_enabled: boolean
  latest?: { version: string; url: string; notes: string; published_at?: string | null } | null
  update_available: boolean
  checked_at?: Ts | null
  error?: string | null
  mode: 'updater' | 'trigger' | 'manual'
  auto_last?: { at: Ts; message: string } | null
  docker: boolean
}

export interface ScheduleSlot {
  enabled: boolean
  every: 'daily' | 'weekly'
  /** 0 = Montag … 6 = Sonntag */
  weekday: number
  /** Minuten seit Mitternacht, Ortszeit */
  minute: number
}

export interface Schedules {
  backup: ScheduleSlot
  update: ScheduleSlot
  utc_offset_min: number
  saved_at?: number
}

export interface SetupStatus {
  setup_required: boolean
  local_login: boolean
}

export type ImportStatus = 'create' | 'update' | 'unchanged' | 'local_edit' | 'local_delete' | 'failed'

export interface ImportReport {
  dry_run: boolean
  total: number
  knowledge: number
  create: number
  update: number
  unchanged: number
  local_edit: number
  local_delete: number
  failed: number
  attachments_skipped: number
  hidden_skipped: number
  unreadable_skipped: number
  done: number
  items: { path: string; status: ImportStatus; message: string | null }[]
  errors: string[]
}

export interface ImportJob {
  id: Id
  source_kind: string
  status: 'running' | 'done' | 'failed'
  report: ImportReport | null
  error: string | null
  created_at: number
  finished_at: number | null
}

/** ZIP hochladen: `dryRun` liefert die Vorschau, sonst startet der Auftrag. */
async function uploadVault<T>(file: File, folder: string, dryRun: boolean, kind: 'vault' | 'backup' = 'vault'): Promise<T> {
  const headers: Record<string, string> = {
    Accept: 'application/json',
    'Content-Type': kind === 'vault' ? 'application/zip' : 'application/octet-stream',
  }
  if (csrf) headers['X-CSRF-Token'] = csrf
  applyWorkspace(headers, `/import/${kind}`, 'POST')
  const res = await fetch(url(`/import/${kind}`, { dry_run: dryRun, folder }), {
    method: 'POST',
    headers,
    body: file,
    credentials: 'same-origin',
  })
  const data = await res.json().catch(() => ({}))
  if (!res.ok) {
    throw new ApiError(
      res.status,
      data.error ?? 'error',
      res.status === 413 ? 'file too large' : (data.message ?? res.statusText),
      data.current_version,
    )
  }
  return data as T
}

export const api = {
  previewVault: (file: File, folder: string) => uploadVault<ImportReport>(file, folder, true),
  importVault: (file: File, folder: string) => uploadVault<ImportJob>(file, folder, false),
  previewBackup: (file: File, folder: string) => uploadVault<ImportReport>(file, folder, true, 'backup'),
  importBackup: (file: File, folder: string) => uploadVault<ImportJob>(file, folder, false, 'backup'),
  previewBlossom: (b: { url: string; token: string; folder: string }) =>
    request<ImportReport>('POST', '/import/blossom', { ...b, dry_run: true }),
  importBlossom: (b: { url: string; token: string; folder: string }) =>
    request<ImportJob>('POST', '/import/blossom', { ...b, dry_run: false }),
  importJob: (id: Id) => request<ImportJob>('GET', `/import/${enc(id)}`),
  importJobs: () => request<ImportJob[]>('GET', '/import'),
  setupStatus: () => request<SetupStatus>('GET', '/setup/status'),
  setup: (body: { token: string; methods: string[]; email: string; password: string }) =>
    request<Session>('POST', '/setup', body),
  setupGoogle: (body: {
    token?: string
    public_url: string
    email?: string
    client_id: string
    client_secret: string
  }) => request<{ redirect_uri: string; restarting: boolean }>('POST', '/setup/google', body),
  backup: () => request<BackupStatus>('GET', '/backup'),
  backupPassword: (password: string) => request<BackupStatus>('POST', '/backup/password', { password }),
  backupRun: () => request<{ started: boolean }>('POST', '/backup/run'),
  update: (refresh = false) => request<UpdateStatus>('GET', `/update${refresh ? '?refresh=true' : ''}`),
  schedule: () => request<Schedules>('GET', '/schedule'),
  saveSchedule: (s: Schedules) => request<Schedules>('PUT', '/schedule', s),
  updateApply: () => request<{ started: boolean }>('POST', '/update/apply'),
  backupDisconnect: () => request<BackupStatus>('DELETE', '/backup/drive'),
  loginWithPassword: (email: string, password: string) =>
    request<Session>('POST', '/session/login', { email, password }),
  session: () => request<Session>('GET', '/session'),
  loginWithToken: (token: string) => request<Session>('POST', '/session/token', { token }),
  logout: () => request<void>('POST', '/session/logout'),
  passkeyLogin: () => signInWithPasskey<Session>((path, body) => request('POST', path, body)),
  invitePreview: (token: string) =>
    request<InvitePreview>('GET', `/invites/${encodeURIComponent(token)}`),
  inviteAccept: (token: string) => request<unknown>('POST', `/invites/${encodeURIComponent(token)}/accept`),
  inviteSignup: (token: string, body: { email: string; password: string; name?: string }) =>
    request<Session>('POST', `/invites/${encodeURIComponent(token)}/signup`, body),
  health: () => request<Health>('GET', '/health'),

  workspaces: () => request<Workspace[]>('GET', '/workspaces'),
  createWorkspace: (name: string) => request<Workspace>('POST', '/workspaces', { name }),
  workspaceMembers: (id: Id) => request<WorkspaceMember[]>('GET', `/workspaces/${enc(id)}/members`),
  setWorkspaceMember: (id: Id, email: string, role: WorkspaceRole) =>
    request<void>('PUT', `/workspaces/${enc(id)}/members`, { email, role }),
  removeWorkspaceMember: (id: Id, userId: Id) =>
    request<void>('DELETE', `/workspaces/${enc(id)}/members/${enc(userId)}`),

  folders: () => request<FolderEntry[]>('GET', '/folders'),
  folder: (path: string) => request<FolderListing>('GET', '/folders/list', undefined, { path }),
  createFolder: (path: string) => request<string>('POST', '/folders', { path }),
  moveFolder: (from: string, to: string) =>
    request<FolderOpResult>('POST', '/folders/move', { from, to }),
  deleteFolder: (path: string, recursive?: boolean) =>
    request<void>('DELETE', '/folders', undefined, recursive ? { path, recursive: true } : { path }),

  notes: (q: {
    folder?: string
    recursive?: boolean
    tag?: string
    include_deleted?: boolean
    limit?: number
    offset?: number
  }) => request<NoteSummary[]>('GET', '/notes', undefined, q),
  note: (id: Id) => request<Note>('GET', `/notes/${enc(id)}`),
  createNote: (n: { title: string; path?: string; body_md?: string; tags?: string[] }) =>
    request<Note>('POST', '/notes', n),
  updateNote: (
    id: Id,
    p: { title?: string; body_md?: string; path?: string; tags?: string[]; version?: number },
  ) => request<Note>('PATCH', `/notes/${enc(id)}`, p),
  moveNotes: (ids: Id[], folder: string) =>
    request<Note[]>('POST', '/notes/move', { ids, folder }),
  renameNote: (id: Id, title: string, version?: number) =>
    request<Note>('POST', `/notes/${enc(id)}/rename`, version !== undefined ? { title, version } : { title }),
  deleteNote: (id: Id, version?: number) =>
    request<Note>('DELETE', `/notes/${enc(id)}`, undefined, { version }),
  noteSuggestions: (id: Id) => request<NoteSuggestions>('GET', `/notes/${enc(id)}/suggestions`),
  noteRevisions: (id: Id) => request<Revision<Note>[]>('GET', `/notes/${enc(id)}/revisions`),
  restoreNote: (id: Id, rev: number, version?: number) =>
    request<Note>('POST', `/notes/${enc(id)}/revisions/${rev}/restore`, undefined, { version }),

  knowledge: (q: { kind?: string; include_deleted?: boolean; limit?: number; offset?: number }) =>
    request<Knowledge[]>('GET', '/knowledge', undefined, q),
  knowledgeItem: (id: Id) => request<Knowledge>('GET', `/knowledge/${enc(id)}`),
  updateKnowledge: (
    id: Id,
    p: { content?: string; kind?: KnowledgeKind; valid_from?: Ts | null; valid_to?: Ts | null; version?: number },
  ) => request<Knowledge>('PATCH', `/knowledge/${enc(id)}`, p),
  deleteKnowledge: (id: Id, version?: number) =>
    request<Knowledge>('DELETE', `/knowledge/${enc(id)}`, undefined, { version }),
  knowledgeRevisions: (id: Id) => request<Revision<Knowledge>[]>('GET', `/knowledge/${enc(id)}/revisions`),
  restoreKnowledge: (id: Id, rev: number, version?: number) =>
    request<Knowledge>('POST', `/knowledge/${enc(id)}/revisions/${rev}/restore`, undefined, { version }),
  maintenance: () => request<MaintenanceReport>('GET', '/maintenance'),

  search: (q: string, scope?: 'notes' | 'knowledge' | 'all', limit = 20) =>
    request<SearchHit[]>('GET', '/search', undefined, { q, scope, limit }),
  entity: (idOrName: string) => request<EntityDetail>('GET', `/entities/${enc(idOrName)}`),
  suggestions: () => request<MergeSuggestion[]>('GET', '/entities/suggestions'),
  mergeEntity: (from: Id, into: Id) =>
    request<Entity>('POST', `/entities/${enc(from)}/merge`, { into }),

  graph: (q: {
    layers?: string
    path?: string
    tags?: string
    since?: number
    limit?: number
    topic_depth?: number
  }) =>
    request<Graph>('GET', '/graph', undefined, q),
  codeGraphs: () => request<CodeGraphSummary[]>('GET', '/code-graphs'),
  codeGraph: (id: Id, limit = 50_000, focus?: string) =>
    request<CodeGraphView>('GET', `/code-graphs/${enc(id)}/graph`, undefined, { limit, focus }),
  deleteCodeGraph: (id: Id, version?: number) =>
    request<CodeGraphSummary>('DELETE', `/code-graphs/${enc(id)}`, undefined, { version }),
  searchCodeSymbols: (q: string, opts?: { graph?: Id; limit?: number }) =>
    request<CodeSymbolHit[]>('GET', '/code-graphs/symbols', undefined, {
      q,
      graph: opts?.graph,
      limit: opts?.limit,
    }),
  neighbors: (kind: NodeKind, id: Id, depth = 1) =>
    request<Graph>('GET', `/graph/node/${kind}/${enc(id)}/neighbors`, undefined, { depth }),

  stats: (days: number) => request<Stats>('GET', '/stats', undefined, { days }),
  clients: () => request<Client[]>('GET', '/clients'),
  revokeClient: (id: Id) => request<void>('DELETE', `/clients/${enc(id)}`),
  audit: (before?: number, limit = 50) =>
    request<AuditEntry[]>('GET', '/audit', undefined, { before, limit }),
  settings: () => request<SettingsResponse>('GET', '/settings'),
  settingsSchema: () => request<SettingsSchema>('GET', '/settings/schema'),
  patchSettings: (patch: SettingsPatch) => request<SettingsResponse>('PATCH', '/settings', patch),
}

export function formatTime(ts: Ts | null | undefined, locale?: Locale) {
  if (!ts) return ''
  return new Date(ts).toLocaleString(getDateLocale(locale), { dateStyle: 'medium', timeStyle: 'short' })
}

export function formatRelativeTime(ts: Ts | null | undefined, nowMs = Date.now(), locale?: Locale): string {
  if (!ts) return ''
  const tr = (key: Parameters<typeof t>[0], vars?: Record<string, string | number>) =>
    locale ? translate(locale, key, vars) : t(key, vars)
  const secs = Math.max(0, Math.floor((nowMs - ts) / 1000))
  if (secs < 60) return tr('time.justNow')
  const mins = Math.floor(secs / 60)
  if (mins < 60) return mins === 1 ? tr('time.minuteAgo') : tr('time.minutesAgo', { n: mins })
  const hours = Math.floor(mins / 60)
  if (hours < 24) return hours === 1 ? tr('time.hourAgo') : tr('time.hoursAgo', { n: hours })
  const days = Math.floor(hours / 24)
  if (days < 30) return days === 1 ? tr('time.dayAgo') : tr('time.daysAgo', { n: days })
  const months = Math.floor(days / 30)
  if (months < 12) return months === 1 ? tr('time.monthAgo') : tr('time.monthsAgo', { n: months })
  const years = Math.floor(days / 365)
  return years === 1 ? tr('time.yearAgo') : tr('time.yearsAgo', { n: years })
}
