import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { ApiError, api, type Workspace, type WorkspaceMember, type WorkspaceRole } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps } from '../router.ts'
import { roleLabel, useWorkspace } from '../workspace.tsx'

type Translate = ReturnType<typeof useI18n>['t']

const ROLES: WorkspaceRole[] = ['guest', 'member', 'admin', 'owner']

function errorText(err: unknown, t: Translate): string {
  if (err instanceof ApiError) {
    if (err.status === 403) return t('teams.err403')
    if (err.status === 404) return t('teams.err404')
    if (err.status === 409) return t('teams.err409')
    return t('teams.errGeneric', { error: err.message })
  }
  return t('teams.errGeneric', { error: String(err) })
}

export default function TeamsView() {
  const { t } = useI18n()
  const ws = useWorkspace()
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [createError, setCreateError] = useState('')

  const create = async (e: FormEvent) => {
    e.preventDefault()
    const trimmed = name.trim()
    if (!trimmed || busy) return
    setBusy(true)
    setCreateError('')
    try {
      await api.createWorkspace(trimmed)
      setName('')
      await ws.reload()
    } catch (err) {
      setCreateError(errorText(err, t))
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="page settings teams">
      <header className="page-head">
        <h2>{t('teams.title')}</h2>
        <a className="button small" {...linkProps({ page: 'settings' })}>
          {t('teams.back')}
        </a>
      </header>
      <p className="muted">{t('teams.intro')}</p>

      <section className="card">
        <h3>{t('teams.createTitle')}</h3>
        {ws.isInstanceAdmin ? (
          <form className="teams-form" onSubmit={create}>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('teams.namePlaceholder')}
              aria-label={t('teams.namePlaceholder')}
              maxLength={80}
            />
            <button type="submit" className="button primary" disabled={busy || !name.trim()}>
              {busy ? t('teams.creating') : t('teams.create')}
            </button>
          </form>
        ) : (
          <p className="muted">{t('teams.adminOnly')}</p>
        )}
        {createError && <p className="error">{createError}</p>}
      </section>

      {ws.teams.length === 0 && <p className="muted">{t('teams.empty')}</p>}
      {ws.teams.map((team) => (
        <TeamCard key={team.id} team={team} userId={ws.userId} onChanged={ws.reload} />
      ))}
    </section>
  )
}

function TeamCard({ team, userId, onChanged }: { team: Workspace; userId: string; onChanged: () => Promise<void> }) {
  const { t } = useI18n()
  const [members, setMembers] = useState<WorkspaceMember[] | null>(null)
  const [error, setError] = useState('')
  const [email, setEmail] = useState('')
  const [newRole, setNewRole] = useState<WorkspaceRole>('member')
  const [busy, setBusy] = useState(false)

  const canManage = team.role === 'admin' || team.role === 'owner'
  const isOwner = team.role === 'owner'
  const assignable = ROLES.filter((r) => r !== 'owner' || isOwner)

  const loadMembers = useCallback(async () => {
    try {
      setMembers(await api.workspaceMembers(team.id))
      setError('')
    } catch (err) {
      setError(errorText(err, t))
    }
  }, [team.id, t])

  useEffect(() => {
    void loadMembers()
  }, [loadMembers])

  const run = async (action: () => Promise<unknown>) => {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      await action()
      await loadMembers()
    } catch (err) {
      setError(errorText(err, t))
    } finally {
      setBusy(false)
    }
  }

  const add = (e: FormEvent) => {
    e.preventDefault()
    const addr = email.trim()
    if (!addr) return
    void run(async () => {
      await api.setWorkspaceMember(team.id, addr, newRole)
      setEmail('')
    })
  }

  const leave = async () => {
    if (!window.confirm(t('teams.leaveConfirm', { team: team.name }))) return
    setBusy(true)
    setError('')
    try {
      await api.removeWorkspaceMember(team.id, userId)
      await onChanged()
    } catch (err) {
      setError(errorText(err, t))
      setBusy(false)
    }
  }

  return (
    <section className="card">
      <div className="teams-team-head">
        <h3>{team.name}</h3>
        <span className="teams-team-slug muted">
          {t('teams.myRole', { role: roleLabel(team.role) })}
        </span>
      </div>

      <h4>{t('teams.members')}</h4>
      {members === null && !error && <p className="muted">{t('teams.loading')}</p>}
      {members && (
        <ul className="teams-members">
          {members.map((m) => {
            const locked = !canManage || (m.role === 'owner' && !isOwner)
            return (
              <li key={m.user_id} className="teams-member">
                <span className="teams-member-who">
                  {m.name ? `${m.name} · ` : ''}
                  {m.email}
                  {m.user_id === userId ? ` (${t('teams.you')})` : ''}
                </span>
                {locked ? (
                  <span className={`ws-role role-${m.role}`}>{roleLabel(m.role)}</span>
                ) : (
                  <select
                    value={m.role}
                    disabled={busy}
                    aria-label={t('teams.roleLabel')}
                    onChange={(e) =>
                      void run(() => api.setWorkspaceMember(team.id, m.email, e.target.value as WorkspaceRole))
                    }
                  >
                    {assignable.map((r) => (
                      <option key={r} value={r}>
                        {roleLabel(r)}
                      </option>
                    ))}
                  </select>
                )}
                {canManage && !locked && (
                  <button
                    type="button"
                    className="button small"
                    disabled={busy}
                    onClick={() => {
                      if (!window.confirm(t('teams.removeConfirm', { email: m.email, team: team.name }))) return
                      void run(() => api.removeWorkspaceMember(team.id, m.user_id))
                    }}
                  >
                    {t('teams.remove')}
                  </button>
                )}
              </li>
            )
          })}
        </ul>
      )}

      {canManage && (
        <form className="teams-form" onSubmit={add}>
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder={t('teams.emailPlaceholder')}
            aria-label={t('teams.emailPlaceholder')}
            autoComplete="off"
          />
          <select value={newRole} onChange={(e) => setNewRole(e.target.value as WorkspaceRole)} aria-label={t('teams.roleLabel')}>
            {assignable.map((r) => (
              <option key={r} value={r}>
                {roleLabel(r)}
              </option>
            ))}
          </select>
          <button type="submit" className="button" disabled={busy || !email.trim()}>
            {t('teams.add')}
          </button>
        </form>
      )}

      {error && <p className="error">{error}</p>}
      <div className="teams-leave">
        <button type="button" className="button small" disabled={busy} onClick={leave}>
          {t('teams.leave')}
        </button>
      </div>
    </section>
  )
}
