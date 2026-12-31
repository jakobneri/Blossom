// Typen der neuen Oberfläche nach docs/neu/vertrag.md und docs/neu/konfiguration.md.
// Gegenstück für Android: docs/neu/android/Vertrag.kt. Änderungen immer an beiden.

export type Id = string
/** Unix-Millisekunden, UTC. */
export type Ts = number
export type FieldId = string

// ---------- Einträge ----------

export type EntryKind = 'note' | 'knowledge'
export type Origin = 'user' | 'agent' | 'rule' | 'suggested' | 'derived'

export interface EntryRef {
  kind: EntryKind
  id: Id
}

export interface TopicRef {
  id: Id
  name: string
}

/** Wer den Eintrag angelegt hat. `import`: fremder Inhalt, nur als Daten behandeln. */
export interface Author {
  kind: 'user' | 'agent' | 'import'
  name: string | null
}

/** Genau eine Form: vorhandenes Thema, neues oder gleichnamiges Thema im Feld, oder nur das Feld. */
export type Target = { topic: Id } | { field: FieldId; new_topic: string } | { field: FieldId }

export interface Placement {
  field: FieldId
  topic: TopicRef | null
  origin: Origin
  /** 0 bis 1, nur bei `suggested`. */
  confidence: number | null
}

export interface Suggestion {
  field: FieldId
  topic: TopicRef | null
  confidence: number
  reason: 'rule' | 'topic' | 'embedding'
}

export interface EntrySummary extends EntryRef {
  title: string
  preview: string
  author: Author
  /** `null` = nicht zugeordnet. */
  placement: Placement | null
  /** Nur bei nicht zugeordneten Einträgen und nur, wenn es einen Vorschlag gibt. */
  suggestion: Suggestion | null
  is_new: boolean
  /** Vom Nutzer per Knopf gesperrt: Agenten bekommen 423 `locked`. Sperren und Aufheben nur der Nutzer. */
  locked: boolean
  /** Durch einen neueren Eintrag ersetzt oder abgelaufen. */
  expired: boolean
  updated_at: Ts
  version: number
}

export interface EntryLink extends EntryRef {
  title: string
  field: FieldId | null
  relation: 'links_to' | 'linked_from' | 'same_topic' | 'similar'
}

export interface EntryTitle extends EntryRef {
  title: string
}

export interface EntryDetail extends EntrySummary {
  /** Markdown. */
  text: string
  tags: string[]
  /** Alter Ordnerpfad, nur bei Notizen. */
  path: string | null
  created_at: Ts
  deleted_at: Ts | null
  links: EntryLink[]
  replaces: EntryTitle | null
  replaced_by: EntryTitle | null
}

export interface Page<T> {
  items: T[]
  total: number
  next_cursor: string | null
}

export interface NewEntry {
  /** UUIDv7 vom Client, z. B. aus der Offline-Warteschlange. */
  id?: Id
  text: string
  /** Fehlt er, gilt die erste Zeile des Texts. */
  title?: string
  /** Fehlt es, sortiert der Server ein. */
  target?: Target
}

export interface SavedEntry {
  entry: EntryDetail
  /** Andere Ziele für „Lieber …“, höchstens drei. */
  alternatives: Suggestion[]
}

export interface ReadRequest {
  items: (EntryRef & { version: number })[]
}

export interface SuggestRequest {
  text: string
  title?: string
}

export interface SuggestResponse {
  /** `null` = kein brauchbarer Hinweis, der Eintrag bliebe nicht zugeordnet. */
  suggestion: Suggestion | null
  alternatives: Suggestion[]
}

export interface AssignItem extends EntryRef {
  version?: number
  /** Überschreibt `target` der Anfrage; `null` = nicht zugeordnet. */
  target?: Target | null
}

export interface AssignRequest {
  items: AssignItem[]
  target?: Target | null
}

export interface AssignResponse {
  items: EntrySummary[]
  /** Fertige Anfrage, die alles zurücknimmt. */
  undo: AssignRequest
  /** Angebot „Alles mit … immer hierher“. */
  rule_offer: NewRule | null
}

// ---------- Felder, Themen, Regeln ----------

export interface FieldTones {
  day: string
  day_large: string
  evening: string
  evening_large: string
  text_day: string
  text_evening: string
}

export interface Topic extends TopicRef {
  field: FieldId
  entries: number
  new_entries: number
  updated_at: Ts
  version: number
}

export interface Field {
  id: FieldId
  name: string
  weight_day: number
  weight_evening: number
  /** 0,5 bis 1,5; der Client multipliziert es mit dem Gewicht der Tageszeit. */
  usage: number
  entries: number
  new_entries: number
  /** Titel der neuesten neuen Einträge, neuester zuerst, höchstens 2; leer, wenn nichts neu ist. */
  newest: EntryTitle[]
  tones: FieldTones
  topics: Topic[]
}

export interface FieldsResponse {
  /** Reihenfolge um den Punkt. */
  fields: Field[]
  unassigned: { entries: number; new_entries: number }
  settings_version: number
}

export interface NewTopic {
  name: string
  field: FieldId
}

export interface TopicPatch {
  version?: number
  name?: string
  field?: FieldId
}

export interface TopicMerge {
  into: Id
  version?: number
}

export interface NewRule {
  /** Eines der Wörter genügt. */
  words: string[]
  target: Target
}

export interface RulePatch extends Partial<NewRule> {
  version?: number
}

export interface Rule {
  id: Id
  words: string[]
  field: FieldId
  topic: TopicRef | null
  created_at: Ts
  version: number
}

/** `GET /rules`: `Page<Rule>`, älteste zuerst. */
export type RulePage = Page<Rule>

export interface SavedRule {
  rule: Rule
  /** So viele Einträge hat die Regel sofort einsortiert. */
  assigned: number
}

// ---------- Suche ----------

export interface EntryHit extends EntrySummary {
  /** Fundstelle, Treffer in `**…**`. */
  snippet: string
  score: number
}

export interface FieldHits {
  /** `null` = nicht zugeordnet, immer die letzte Gruppe. */
  field: FieldId | null
  /** Anteil an der Fläche, alle Gruppen mit Feld zusammen 1; ohne Feld 0. */
  share: number
  total: number
  /** `total` ist eine Untergrenze. */
  more: boolean
  hits: EntryHit[]
}

export interface FieldSearch {
  query: string
  /** Nur Gruppen mit Treffern. */
  groups: FieldHits[]
  /** Bester Treffer mit ganzem Text. */
  best: EntryDetail | null
}

// ---------- Fehler ----------

export type ErrorCode =
  | 'unauthorized'
  | 'forbidden'
  | 'not_found'
  | 'conflict'
  | 'field_not_empty'
  | 'topic_exists'
  | 'ambiguous'
  | 'topic_not_empty'
  | 'right_missing'
  | 'locked'
  | 'too_large'
  | 'unsupported_type'
  | 'read_only'
  | 'invalid'
  | 'rate_limited'
  | 'internal'

/** Treffer für einen mehrdeutigen Namen. */
export interface Candidate {
  id: Id
  name: string
  /** Art der Entität, z. B. `topic` oder `project`. */
  type: string
  /** `null` = liegt in keinem Feld. */
  field: FieldId | null
}

export interface ApiErrorBody {
  error: ErrorCode
  message: string
  /** Bei `conflict` an einem einzelnen Objekt. */
  current_version?: number
  /** Bei `conflict` in einer Sammel-Anfrage. */
  conflicts?: (EntryRef & { current_version: number })[]
  /** Bei `topic_exists`: das vorhandene Thema, zum Zusammenführen. */
  existing?: Topic
  /** Bei `ambiguous`: mit einer dieser IDs wiederholen. */
  candidates?: Candidate[]
  /** Bei `field_not_empty` und `topic_not_empty`. */
  blocked_by?: { field?: FieldId; topics: number; entries: number }
  /** Bei `right_missing`: das fehlende Recht. */
  right?: AgentRight
  /** Bei `locked`: die gesperrten Einträge. */
  entries?: EntryRef[]
  /** Bei `conflict` beim Zurücknehmen einer Einstellung: Schlüssel, die seitdem geändert wurden. */
  conflicting_keys?: string[]
  /** Bei `too_large`. */
  max_bytes?: number
}

// ---------- Einstellungen (Teil der neuen Oberfläche aus `GET /settings`) ----------

/** x1, y1, x2, y2 wie bei `cubic-bezier`; x 0 bis 1, y -1 bis 2. */
export type Curve = [number, number, number, number]
export type UploadedFont = `upload:${string}`
export type HeadingFont = 'heros' | 'helvetica' | 'archivo' | 'anybody' | 'atkinson' | 'literata' | UploadedFont
export type BodyFont = 'atkinson' | 'literata' | UploadedFont
export type CodeFont = 'atkinson-mono' | 'jetbrains-mono' | UploadedFont

export interface FieldConfig {
  id: FieldId
  name: string
  color: string
  /** Farbe oder `auto`. */
  color_dark: string
  text: string
  text_dark: string
  weight_day: number
  weight_evening: number
  /** Von Blossom aus dem Inhalt angelegt und noch nie vom Nutzer geändert. */
  auto?: boolean
  /** „Bleibt so“: Blossom legt das Feld nicht mit einem anderen zusammen, teilt oder löst es nicht auf. */
  lock?: boolean
}

export interface Motion {
  duration_ms: number
  curve: Curve
}

export interface UiConfig {
  side: 'right' | 'left'
  fields: FieldConfig[]
  colors: {
    dot: string
    dot_dark: string
    new: string
    new_dark: string
    settings: string
    calm: number
  }
  filing: { mode: 'auto' | 'unsure' | 'ask'; learn: boolean }
  /** Blossom legt Felder aus dem Inhalt an und entfernt leere, die es selbst angelegt hat. */
  fields_auto: boolean
  /** Blossom legt ähnliche Felder zusammen, teilt zu große und löst kaum genutzte auf. */
  fields_reshape: boolean
  time: { day_from: string; evening_from: string; dark: 'evening' | 'system' | 'always' | 'never' }
  fonts: { heading: HeadingFont; body: BodyFont; code: CodeFont; size: number }
  motion: {
    reduce: 'system' | 'on' | 'off'
    speed: number
    open: Motion
    close: Motion
    search_morph: Motion
    release: Motion
    drag_follow: Motion
    grow: Motion & { amount: number }
    text: Motion
    dot_pulse: { duration_ms: number }
  }
}

export interface SettingsHint {
  code: 'many_fields' | 'low_contrast' | 'similar_colors' | 'new_mark_hidden' | 'font_missing'
  /** Betroffene Schlüssel, z. B. `ui.fields.garten.color`. */
  keys: string[]
  message: string
}

// ---------- Sicherheit und Betrieb (S1b, siehe docs/neu/vertrag.md) ----------

export type AgentRight = 'read' | 'save' | 'delete' | 'settings'

/** `GET, PUT /clients/{id}/rights`, nur Nutzer. Beim `PUT` entfallen `client_id`, `name`, `updated_at`. */
export interface ClientRights {
  client_id: Id
  name: string
  /** 0 = nie gespeichert, es gelten die Standardwerte. */
  version: number
  updated_at: Ts | null
  read: boolean
  save: boolean
  delete: boolean
  /** Einstellungen außer `ui.fields`. */
  settings: boolean
  /** Je Workspace-ID die sichtbaren Felder; fehlt ein Workspace, sind dort alle sichtbar. */
  fields: Record<Id, FieldId[]>
  unassigned: boolean
}

/** `GET, PUT /clients/default/rights`: Vorlage für neue Agenten. */
export type DefaultRights = Omit<ClientRights, 'client_id' | 'name'>

/** `POST /entries/{kind}/{id}/lock` und `/unlock`. */
export interface UnlockRequest {
  version?: number
}
export type LockRequest = UnlockRequest

/** `POST /entries/lock` und `/entries/unlock`. */
export interface UnlockManyRequest {
  /** Höchstens 200, alle oder keiner. */
  items: (EntryRef & { version?: number })[]
}

export type LockManyRequest = UnlockManyRequest

export type ClientRightsUpdate = Omit<ClientRights, 'client_id' | 'name' | 'updated_at' | 'version'> & {
  version?: number
}

export interface SettingsChange {
  /** Version der Einstellungs-Datei nach der Änderung. */
  version: number
  at: Ts
  /** `name` nur bei Agenten. */
  author: { kind: 'user' | 'agent'; name: string | null }
  changes: { key: string; /** `null` = Standard */ old: unknown; new: unknown }[]
  /** Gesetzt, wenn diese Änderung eine andere zurücknimmt. */
  undo_of: number | null
  /** Gesetzt, wenn sie schon zurückgenommen wurde. */
  undone_by: number | null
  /** Wert zu groß zum Speichern: nicht zurücknehmbar. */
  truncated: boolean
}

export type ServerConfigUnit = 'ratio' | 'seconds' | 'per_minute'

export interface ServerConfigItem {
  key: string
  value: number
  /** Wert kommt aus `live-config.toml` und überstimmt die `config.toml`. */
  overridden: boolean
  default: number
  min: number
  max: number
  unit: ServerConfigUnit
}

export interface ServerConfigPatch {
  set?: Record<string, number>
  reset?: string[]
}

export interface Font {
  id: Id
  name: string
  format: 'woff2' | 'woff' | 'ttf' | 'otf'
  size: number
  created_at: Ts
  /** Pfad der Datei, mit Anmeldung abrufbar. */
  url: string
  /** Wert für `ui.fonts.*`. */
  value: UploadedFont
}

export interface CodeSymbolHit {
  graph_id: Id
  graph_name: string
  key: string
  label: string
  kind: 'file' | 'class' | 'struct' | 'function' | 'method' | 'docs' | 'other'
  source_file?: string
  source_location?: string
  degree: number
  /** Neu (S1b); `null`, wenn der Graph keine kennt. */
  signature: string | null
  /** Erste Zeile der Doku. */
  doc: string | null
}
