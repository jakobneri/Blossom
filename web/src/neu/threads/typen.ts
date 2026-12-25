// Antworten von /threads, /agent-calls und /agent-wake (docs/neu/vertrag.md, ADR 0031).
export interface ThreadKurz {
  id: string
  title: string
  status: 'open' | 'done'
  created_by: string
  created_at: number
  last_message_at: number
  version: number
  unread: number
  messages: number
  open_calls: number
}

export interface Autor {
  kind: 'user' | 'agent'
  name: string
  owner: string | null
  mine: boolean
}

export interface Nachricht {
  id: string
  author: Autor
  body_md: string
  reply_to: string | null
  created_at: number
}

export interface Ruf {
  id: string
  message_id: string
  client_id: string
  agent: string
  owner: string
  requested_by: string
  status: 'pending' | 'approved' | 'done' | 'denied'
  created_at: number
  mine: boolean
  /** Zustellung an die Weck-Adresse; fehlt ohne Wecker. */
  wake?: 'sent' | 'failed'
}

export interface ThreadDetail {
  thread: ThreadKurz
  messages: Nachricht[]
  more: boolean
  calls: Ruf[]
}

export interface RufbarerAgent {
  client_id: string
  name: string
  owner: string
  mine: boolean
  wake_by: 'owner' | 'members' | 'off'
  needs_approval: boolean
}

export interface Anfrage {
  id: string
  thread_id: string
  thread_title: string
  workspace: string
  agent: string
  requested_by: string
  excerpt: string
  created_at: number
}

export interface Weckwahl {
  client_id: string
  name: string
  wake_by: 'owner' | 'members' | 'off'
  hook_url: string | null
}
