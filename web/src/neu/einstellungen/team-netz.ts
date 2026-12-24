// Aufrufe für Einladungslinks, Agenten im Team, Übertragen und Passkeys (docs/neu/vertrag.md).
import { request } from '../kern/api.ts'

export interface Invite {
  id: string
  email: string | null
  role: 'guest' | 'member' | 'admin'
  created_at: number
  expires_at: number
}
export interface NewInvite extends Invite {
  token: string
}
export interface PasskeyInfo {
  id: string
  name: string
  created_at: number
  last_used: number | null
}
export interface TeamRef {
  id: string
  name: string
  slug: string
  agent_write: 'on' | 'off'
}

/** Der Link, den die eingeladene Person öffnet: eine Seite der Anmeldung, nicht der Oberfläche. */
export const inviteUrl = (token: string) => `${location.origin}/?einladung=${encodeURIComponent(token)}`

export const listInvites = (team: string) => request<Invite[]>('GET', `/workspaces/${team}/invites`)
export const createInvite = (team: string, body: { role: string; email?: string; days: number; linked?: boolean }) =>
  request<NewInvite>('POST', `/workspaces/${team}/invites`, body)
export const revokeInvite = (team: string, id: string) => request<void>('DELETE', `/workspaces/${team}/invites/${id}`)

export const setAgentWrite = (team: string, value: 'on' | 'off') => request<void>('PATCH', `/workspaces/${team}`, { agent_write: value })
export const teamsWithPolicy = async (): Promise<TeamRef[]> =>
  (await request<(TeamRef & { kind: string })[]>('GET', '/workspaces')).filter((w) => w.kind === 'team')

export const grantedTeams = async (client: string): Promise<string[]> => (await request<{ workspaces: string[] }>('GET', `/clients/${client}/workspaces`)).workspaces
export const grantTeams = (client: string, workspaces: string[]) => request<unknown>('PUT', `/clients/${client}/workspaces`, { workspaces })

export const shareEntry = (from: string, body: { to: string; kind: 'note' | 'knowledge'; id: string; mode: 'copy' | 'move' }) =>
  request<{ id: string }>('POST', `/workspaces/${from}/share`, body)

export const listPasskeys = () => request<PasskeyInfo[]>('GET', '/session/passkeys')
export const removePasskey = (id: string) => request<void>('DELETE', `/session/passkeys/${id}`)

import { passkeysSupported, registerPasskey } from '../../webauthn.ts'

export { passkeysSupported }
const post = <T>(path: string, body?: unknown) => request<T>('POST', path, body)
export const addPasskey = (name: string) => registerPasskey<PasskeyInfo>(post, name)

export interface RemoteTeam {
  id: string
  name: string
  slug: string
  role: string
}
export interface RemoteInstance {
  id: string
  name: string
  base_url: string
  created_at: number
  last_ok_at: number | null
}
export interface RemoteLinked extends RemoteInstance {
  teams: RemoteTeam[]
}

export const listRemotes = () => request<RemoteInstance[]>('GET', '/remote-instances')
export const linkRemote = (body: { name: string; url: string; token: string }) => request<RemoteLinked>('POST', '/remote-instances', body)
export const unlinkRemote = (id: string) => request<void>('DELETE', `/remote-instances/${id}`)
export const remoteTeams = (id: string) => request<RemoteTeam[]>('GET', `/remote-instances/${id}/teams`)

export interface Proposal {
  id: string
  agent: string
  from_workspace: string
  from_name: string
  to_workspace: string
  to_name: string
  kind: 'note' | 'knowledge'
  entry_id: string
  mode: 'copy' | 'move'
  title: string
  /** Anfang des Inhalts beim Vorschlag; Inhalt eines Agenten, nur anzeigen. */
  excerpt: string
  created_at: number
}
export const listProposals = () => request<Proposal[]>('GET', '/share-proposals')
export const decideProposal = (id: string, accept: boolean) => request<void>('POST', `/share-proposals/${id}/${accept ? 'accept' : 'reject'}`)
