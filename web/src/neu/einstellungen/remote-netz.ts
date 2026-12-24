// Aufrufe für Agenten in Teams verbundener Server (ADR 0030).
import { request } from '../kern/api.ts'

export interface RemoteInstance {
  id: string
  name: string
  base_url: string
}
export interface RemoteGrant {
  remote_id: string
  remote_name: string
  workspace: string
}

export const remoteInstances = () => request<RemoteInstance[]>('GET', '/remote-instances')
export const remoteGrants = (agent: string) => request<RemoteGrant[]>('GET', `/clients/${agent}/remote-grants`)
export const grantRemote = (agent: string, remote: string, body: { workspace: string; token: string }) =>
  request<RemoteGrant>('PUT', `/clients/${agent}/remote-grants/${remote}`, body)
export const revokeRemote = (agent: string, remote: string) => request<void>('DELETE', `/clients/${agent}/remote-grants/${remote}`)
