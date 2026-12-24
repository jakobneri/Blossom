// Texte für Agenten in Teams verbundener Server. Begriffe: docs/neu/glossar.md.
const de = {
  'verbunden.grant.title': 'Teams auf verbundenen Servern',
  'verbunden.grant.line': '{team} auf {server}',
  'verbunden.grant.server': 'Verbundener Server',
  'verbunden.grant.team': 'Team (Kurzname dort)',
  'verbunden.grant.token': 'Agent-Token des anderen Servers',
  'verbunden.grant.add': 'Freigeben',
  'verbunden.grant.working': 'Prüft …',
  'verbunden.grant.revoke': 'entziehen',
  'verbunden.grant.failed': 'Freigeben fehlgeschlagen',
  'verbunden.grant.revoke_failed': 'Entziehen fehlgeschlagen',
  'verbunden.grant.invalid': 'Der Token muss dort ein Agent sein und das Team sehen.',
  'verbunden.grant.token_hint':
    'Lege auf dem anderen Server unter Agenten einen eigenen Agenten an und gib ihm dort das Team frei. Nimm dessen Token, nicht deinen eigenen. Dort gelten dann die Regeln für Agenten, und das Protokoll dort zeigt den Agenten.',
  'verbunden.grant.warn':
    'Mit der Freigabe liest dieser Agent in dem Team und kann dort schreiben, wenn es Agenten das erlaubt. Es gibt kein Werkzeug zum Übertragen, aber der Agent kann Inhalte, die er bei dir liest, in zwei Schritten dorthin schreiben. Gib nur frei, wenn du das willst.',
}

const en: Record<keyof typeof de, string> = {
  'verbunden.grant.title': 'Teams on connected servers',
  'verbunden.grant.line': '{team} on {server}',
  'verbunden.grant.server': 'Connected server',
  'verbunden.grant.team': 'Team (short name there)',
  'verbunden.grant.token': 'Agent token of the other server',
  'verbunden.grant.add': 'Approve',
  'verbunden.grant.working': 'Checking …',
  'verbunden.grant.revoke': 'withdraw',
  'verbunden.grant.failed': 'Approving failed',
  'verbunden.grant.revoke_failed': 'Withdrawing failed',
  'verbunden.grant.invalid': 'The token must be an agent there and see the team.',
  'verbunden.grant.token_hint':
    'On the other server, create a separate agent under Agents and approve the team for it there. Use its token, not your own. The rules for agents apply there, and the log there shows the agent.',
  'verbunden.grant.warn':
    'With this approval the agent reads in that team and can write there if the team lets agents. There is no tool for transferring, but the agent can write things it reads from you into that team in two steps. Approve only if you want that.',
}

export default { de, en }
