// REST-Client der neuen Oberfläche. Endpunkte und Typen: docs/neu/vertrag.md.
import type { ApiErrorBody, FieldsResponse, UiConfig } from '../api-typen.ts'
import { text, type TextKey } from '../texte/index.ts'
import { readUi } from './standard.ts'

export interface NeuApi {
  /** Meldet die Sitzung an und merkt sich das CSRF-Token für schreibende Anfragen. */
  session(): Promise<void>
  ui(): Promise<UiConfig>
  fields(): Promise<FieldsResponse>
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

const httpApi: NeuApi = {
  async session() {
    csrf = (await request<{ csrf_token: string }>('GET', '/session')).csrf_token
  },
  async ui() {
    return readUi((await request<{ values: unknown }>('GET', '/settings')).values)
  },
  fields: () => request('GET', '/fields'),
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
}

/** „{Aktion} fehlgeschlagen: {Grund}“ nach dem Glossar. */
export function errorText(action: string, error: unknown): string {
  const key = error instanceof ApiError ? (REASONS[error.status] ?? 'kern.reason.server') : 'kern.reason.server'
  return text('kern.failed', { action, reason: text(key) })
}
