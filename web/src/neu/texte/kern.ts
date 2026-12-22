// Texte des Kerns. Begriffe und Ton: docs/neu/glossar.md.
const de = {
  'kern.loading': 'Lädt …',
  'kern.load': 'Laden',
  'kern.failed': '{action} fehlgeschlagen: {reason}',
  'kern.reason.offline': 'keine Verbindung',
  'kern.reason.unauthorized': 'nicht angemeldet',
  'kern.reason.forbidden': 'keine Berechtigung',
  'kern.reason.not_found': 'nicht gefunden',
  'kern.reason.server': 'Fehler im Server',
  'kern.retry': 'Neu laden',
  'kern.sign_in': 'Anmelden',
  'kern.not_found.title': 'Seite nicht gefunden',
  'kern.not_found.text': 'Unter dieser Adresse gibt es nichts.',
  'kern.new_count': '{count} neu',
  'kern.unassigned': '{count} nicht zugeordnet',
  'kern.fields': 'Felder',
  'felder.dot': 'Suchen und speichern',
  'felder.back': 'Zurück',
}

const en: Record<keyof typeof de, string> = {
  'kern.loading': 'Loading …',
  'kern.load': 'Load',
  'kern.failed': '{action} failed: {reason}',
  'kern.reason.offline': 'no connection',
  'kern.reason.unauthorized': 'not signed in',
  'kern.reason.forbidden': 'not permitted',
  'kern.reason.not_found': 'not found',
  'kern.reason.server': 'server error',
  'kern.retry': 'Reload',
  'kern.sign_in': 'Sign in',
  'kern.not_found.title': 'Page not found',
  'kern.not_found.text': 'There is nothing at this address.',
  'kern.new_count': '{count} new',
  'kern.unassigned': '{count} not assigned',
  'kern.fields': 'Fields',
  'felder.dot': 'Search and save',
  'felder.back': 'Back',
}

export default { de, en }
