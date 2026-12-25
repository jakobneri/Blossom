import { request } from '../kern/api.ts'
import type { Anfrage, RufbarerAgent, ThreadDetail, ThreadKurz, Weckwahl } from './typen.ts'

/** Alle Aufrufe; der Bereich (X-Workspace) kommt aus `kern/bereich.ts`. */
export const threadQuelle = {
  liste: () => request<ThreadKurz[]>('GET', '/threads'),
  thread: (id: string) => request<ThreadDetail>('GET', `/threads/${id}`),
  anlegen: (title: string, body_md: string, call: string[]) => request<ThreadDetail>('POST', '/threads', { title, body_md: body_md || undefined, call }),
  schreiben: (id: string, body_md: string, call: string[]) => request<unknown>('POST', `/threads/${id}/messages`, { body_md, call }),
  status: (id: string, status: 'open' | 'done') => request<ThreadKurz>('PATCH', `/threads/${id}`, { status }),
  /** Legt aus einer Nachricht einen Eintrag im gewählten Team an (der Server ordnet ihn ein). */
  alsEintrag: (title: string, text: string) => request<unknown>('POST', '/entries', { title, text }),
  agenten: () => request<RufbarerAgent[]>('GET', '/threads/agents'),
  anfragen: () => request<Anfrage[]>('GET', '/agent-calls'),
  entscheiden: (id: string, ja: boolean) => request<void>('POST', `/agent-calls/${id}/${ja ? 'approve' : 'deny'}`),
  weckwahl: () => request<Weckwahl[]>('GET', '/agent-wake'),
  hookSetzen: (id: string, url: string) => request<{ url: string; secret: string }>('PUT', `/agent-wake/${id}/hook`, { url }),
  hookLoeschen: (id: string) => request<void>('DELETE', `/agent-wake/${id}/hook`),
  weckenSetzen: (id: string, wake_by: string) => request<void>('PUT', `/agent-wake/${id}`, { wake_by }),
}
