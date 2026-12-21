import type { CSSProperties } from 'react'
import { useI18n } from '../i18n.tsx'
import { roleLabel, useWorkspace, workspaceHue } from '../workspace.tsx'
import type { Workspace } from '../api.ts'

function initials(ws: Workspace | null): string {
  return ws ? ws.name.trim().slice(0, 2).toUpperCase() : ''
}

/** Umschalter Persönlich | Team … in der Kopfzeile: zeigt immer, wo man gerade schreibt. */
export default function WorkspaceSwitcher() {
  const { t } = useI18n()
  const ws = useWorkspace()
  const current = ws.active ?? ws.personal

  return (
    <span className="ws-switcher" data-tip={t('ws.switchTip')} data-tip-pos="bottom-end">
      <span className="ws-badge" style={{ '--ws-hue': workspaceHue(current) } as CSSProperties} aria-hidden="true">
        {initials(current) || '·'}
      </span>
      <select
        className="ws-select"
        value={ws.active?.id ?? ''}
        onChange={(e) => ws.switchTo(e.target.value || null)}
        aria-label={t('ws.label')}
      >
        <option value="">{t('ws.personal')}</option>
        {ws.teams.map((team) => (
          <option key={team.id} value={team.id}>
            {team.name} · {roleLabel(team.role)}
          </option>
        ))}
      </select>
      {ws.active && <span className={`ws-role role-${ws.active.role}`}>{roleLabel(ws.active.role)}</span>}
    </span>
  )
}
