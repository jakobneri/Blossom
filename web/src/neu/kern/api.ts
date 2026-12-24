// REST-Client der neuen Oberfläche. Endpunkte und Typen: docs/neu/vertrag.md.
import type {
  ApiErrorBody,
  AssignRequest,
  AssignResponse,
  EntryDetail,
  EntryKind,
  EntrySummary,
  FieldSearch,
  FieldsResponse,
  Id,
  NewEntry,
  NewRule,
  NewTopic,
  Page,
  ReadRequest,
  SavedEntry,
  SavedRule,
  SuggestRequest,
  SuggestResponse,
  Topic,
  TopicMerge,
  TopicPatch,
  UiConfig,
} from '../api-typen.ts'
import type { CodeSymbolHit } from '../../api.ts'
import type { CodeAnsicht, Stelle } from '../code/typen.ts'
import { text, type TextKey } from '../texte/index.ts'
import { readUi } from './standard.ts'
import { verbotenFuerGast, workspaceHeader } from './bereich.ts'

export interface NeuApi {
  /** Meldet die Sitzung an und merkt sich das CSRF-Token für schreibende Anfragen. */
  session(): Promise<void>
  ui(): Promise<UiConfig>
  fields(): Promise<FieldsResponse>
  entries(query: EntryQuery): Promise<Page<EntrySummary>>
  entry(kind: EntryKind, id: Id): Promise<EntryDetail>
  /** Markiert als gelesen, sobald der Text zu sehen ist (`POST /entries/read`). */
  markRead(items: ReadRequest['items']): Promise<void>
  search(query: string): Promise<FieldSearch>
  /** Ziel für einen Text, ohne etwas zu speichern. */
  suggest(body: SuggestRequest): Promise<SuggestResponse>
  /** Neuer Eintrag; ohne `target` sortiert der Server ein. */
  save(body: NewEntry): Promise<SavedEntry>
  assign(body: AssignRequest): Promise<AssignResponse>
  addRule(rule: NewRule): Promise<SavedRule>
  /** Titel und Text ändern; 409 `conflict`, wenn `version` nicht mehr die aktuelle ist. */
  update(kind: EntryKind, id: Id, patch: EntryPatch): Promise<void>
  /** Frühere Fassungen, neueste zuerst. */
  versions(kind: EntryKind, id: Id): Promise<Fassung[]>
  /** Holt eine frühere Fassung zurück; das ist selbst eine neue Fassung. */
  restoreVersion(kind: EntryKind, id: Id, fassung: number, version: number): Promise<void>
  /** Löschen: Der Eintrag liegt danach im Papierkorb und lässt sich zurückholen. */
  remove(kind: EntryKind, id: Id, version: number): Promise<void>
  /** Endgültig löschen: nur ein schon gelöschter Eintrag, nur der Nutzer; danach gibt es ihn nicht mehr. */
  purge(kind: EntryKind, id: Id, version: number): Promise<void>
  /** Thema anlegen (im gewählten Feld); gibt es den Namen dort schon, 409 `topic_exists`. */
  createTopic(body: NewTopic): Promise<Topic>
  /** Umbenennen oder in ein anderes Feld verschieben; alle Einträge ziehen mit. */
  updateTopic(id: Id, patch: TopicPatch): Promise<Topic>
  /** Alle Einträge und Regeln in ein anderes Thema überführen; das Thema entfällt. */
  mergeTopic(id: Id, body: TopicMerge): Promise<Topic>
  /** Sperren und Aufheben nur der Nutzer. */
  lock(kind: EntryKind, id: Id, version?: number): Promise<void>
  unlock(kind: EntryKind, id: Id, version?: number): Promise<void>
  /** Stellen im Code, deren Name oder Datei passt; die beste zuerst. */
  symbols(query: string): Promise<CodeHit[]>
  /** Ansicht eines Code-Graphen für die Seite einer Stelle. */
  code(graph?: Id): Promise<CodeAnsicht | null>
}

/** Was beim Ändern mitgeht; bei Agent-Wissen steht der Titel in der ersten Zeile des Texts und `title` entfällt. */
export interface EntryPatch {
  version: number
  title?: string
  text?: string
}

/** Eine frühere Fassung eines Eintrags. */
export interface Fassung {
  version: number
  ts: number
  title: string
  text: string
  /** Schon gelöscht, als diese Fassung entstand. */
  deleted?: boolean
  /** Wer sie gespeichert hat: Name eines anderen Mitglieds oder Agenten; ohne Namen warst du es selbst. */
  von?: string | null
}

export interface CodeHit extends Stelle {
  graph: Id
}

/** Filter für `GET /entries`; `unassigned` gilt nicht zusammen mit `field` oder `topic`. */
export interface EntryQuery {
  field?: string
  topic?: Id
  unassigned?: boolean
  new?: boolean
  /** Papierkorb (nur Nutzer). */
  deleted?: boolean
  limit?: number
  cursor?: string
}

/** `status` 0 = Server nicht erreichbar. */
export class ApiError extends Error {
  status: number
  body: Partial<ApiErrorBody>

  constructor(status: number, body: Partial<ApiErrorBody>) {
    super(body.message ?? `HTTP ${status}`)
    this.status = status
    this.body = body
  }
}

let csrf = ''

export async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  if (method !== 'GET') headers['X-CSRF-Token'] = csrf
  const workspace = workspaceHeader(path)
  if (workspace) headers['X-Workspace'] = workspace
  if (verbotenFuerGast(method, path)) throw new ApiError(403, { error: 'forbidden' })
  let res: Response
  try {
    res = await fetch(`/api/v1${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: 'same-origin',
    })
  } catch {
    throw new ApiError(0, {})
  }
  if (res.status === 204) return undefined as T
  const data: unknown = await res.json().catch(() => ({}))
  if (!res.ok) throw new ApiError(res.status, data as Partial<ApiErrorBody>)
  return data as T
}

/** Pfad der alten Endpunkte, über die Ändern und frühere Fassungen laufen. */
const path = (kind: EntryKind) => (kind === 'note' ? 'notes' : 'knowledge')

const httpApi: NeuApi = {
  async session() {
    csrf = (await request<{ csrf_token: string }>('GET', '/session')).csrf_token
  },
  async ui() {
    return readUi((await request<{ values: unknown }>('GET', '/settings')).values)
  },
  fields: () => request('GET', '/fields'),
  entries(query) {
    const params = new URLSearchParams()
    for (const [key, value] of Object.entries(query)) if (value !== undefined && value !== false) params.set(key, String(value))
    return request('GET', `/entries?${params}`)
  },
  entry: (kind, id) => request('GET', `/entries/${kind}/${id}`),
  async markRead(items) {
    await request('POST', '/entries/read', { items })
  },
  search: (query) => request('GET', `/search/fields?q=${encodeURIComponent(query)}&per_field=3`),
  suggest: (body) => request('POST', '/entries/suggest', body),
  save: (body) => request('POST', '/entries', body),
  assign: (body) => request('POST', '/entries/assign', body),
  addRule: (rule) => request('POST', '/rules', rule),
  async update(kind, id, patch) {
    const body = kind === 'note' ? { version: patch.version, title: patch.title, body_md: patch.text } : { version: patch.version, content: patch.text }
    await request('PATCH', `/${path(kind)}/${id}`, body)
  },
  async versions(kind, id) {
    const list = await request<{ version: number; ts: number; author?: { kind: string; name: string | null } | null; snapshot: { title?: string; body_md?: string; content?: string; deleted_at?: number | null } }[]>('GET', `/${path(kind)}/${id}/revisions`)
    return list.map((r) => {
      const body = r.snapshot.body_md ?? r.snapshot.content ?? ''
      return { version: r.version, ts: r.ts, title: r.snapshot.title ?? body.split('\n')[0], text: body, deleted: r.snapshot.deleted_at != null, von: r.author?.name ?? null }
    })
  },
  async restoreVersion(kind, id, fassung, version) {
    await request('POST', `/${path(kind)}/${id}/revisions/${fassung}/restore?version=${version}`)
  },
  async remove(kind, id, version) {
    await request('DELETE', `/${path(kind)}/${id}?version=${version}`)
  },
  async purge(kind, id, version) {
    await request('DELETE', `/entries/${kind}/${id}?permanent=true&version=${version}`)
  },
  createTopic: (body) => request('POST', '/topics', body),
  updateTopic: (id, patch) => request('PATCH', `/topics/${id}`, patch),
  mergeTopic: (id, body) => request('POST', `/topics/${id}/merge`, body),
  async lock(kind, id, version) {
    await request('POST', `/entries/${kind}/${id}/lock`, { version })
  },
  async unlock(kind, id, version) {
    await request('POST', `/entries/${kind}/${id}/unlock`, { version })
  },
  async symbols(query) {
    const hits = await request<(CodeSymbolHit & { signature?: string | null; doc?: string | null })[]>('GET', `/code-graphs/symbols?q=${encodeURIComponent(query)}&limit=30`)
    return hits.map((h) => ({
      graph: h.graph_id,
      key: h.key,
      name: h.label,
      kind: h.kind,
      datei: h.source_file ?? null,
      zeile: h.kind === 'file' ? null : Number(/\d+/.exec(h.source_location ?? '')?.[0] ?? 0) || null,
      grad: h.degree,
      signatur: h.signature ?? null,
      doku: h.doc ?? null,
    }))
  },
  code: async (graph) => (await import('../code/quelle.ts')).codeQuelleLive.ansicht(graph),
}

/**
 * Mock-Daten nur im Dev-Server: `VITE_NEU_MOCK=1` oder `?mock=1` in der Adresse (`?mock=0` schaltet
 * ab, gilt für den Tab). Im Build fällt der Zweig samt mock.ts weg.
 */
function mockRequested(): boolean {
  const param = new URLSearchParams(location.search).get('mock')
  if (param !== null) sessionStorage.setItem('neu_mock', param)
  return (sessionStorage.getItem('neu_mock') ?? import.meta.env.VITE_NEU_MOCK) === '1'
}

export async function createApi(): Promise<NeuApi> {
  if (import.meta.env.DEV && mockRequested()) return (await import('./mock.ts')).mockApi()
  return httpApi
}

const REASONS: Record<number, TextKey> = {
  0: 'kern.reason.offline',
  401: 'kern.reason.unauthorized',
  403: 'kern.reason.forbidden',
  404: 'kern.reason.not_found',
  409: 'kern.reason.conflict',
  422: 'kern.reason.invalid',
  423: 'kern.reason.locked',
}

/** „{Aktion} fehlgeschlagen: {Grund}“ nach dem Glossar. */
export function errorText(action: string, error: unknown): string {
  const empty = error instanceof ApiError && (error.body.error === 'field_not_empty' || error.body.error === 'topic_not_empty')
  const key = empty ? 'kern.reason.not_empty' : error instanceof ApiError ? (REASONS[error.status] ?? 'kern.reason.server') : 'kern.reason.server'
  return text('kern.failed', { action, reason: text(key) })
}
