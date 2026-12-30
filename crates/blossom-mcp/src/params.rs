//! Tool-Parameter. Eigene Typen statt der Domain-Typen, damit das JSON-Schema für
//! Agenten knapp und gut beschrieben ist.

use blossom_service::domain::{EntityRef, KnowledgeKind};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Entity {
    /// Name des Themas, z. B. "Raspberry Pi", "Blossom", "Audi A3". Nicht den Besitzer
    /// des Gedächtnisses: dass alles ihn betrifft, ist implizit.
    pub name: String,
    /// Typ, z. B. person, place, project, device, concept (Standard: concept)
    #[serde(rename = "type")]
    pub entity_type: Option<String>,
}

pub fn entities(v: Option<Vec<Entity>>) -> Option<Vec<EntityRef>> {
    v.map(|v| {
        v.into_iter()
            .map(|e| EntityRef {
                name: e.name,
                entity_type: e.entity_type,
            })
            .collect()
    })
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Fact,
    Preference,
    Reference,
    Summary,
}

impl From<Kind> for KnowledgeKind {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Fact => KnowledgeKind::Fact,
            Kind::Preference => KnowledgeKind::Preference,
            Kind::Reference => KnowledgeKind::Reference,
            Kind::Summary => KnowledgeKind::Summary,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Notes,
    Knowledge,
    All,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Search {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Suchbegriffe (Volltext, alle Wörter; letzter Begriff auch als Wortanfang)
    pub query: String,
    /// notes = Notizen des Nutzers, knowledge = Agent-Wissen, all = beides (Standard)
    pub scope: Option<Scope>,
    /// Nur Notizen in diesem Ordner (rekursiv), z. B. "Projekte/Blossom"
    pub path: Option<String>,
    /// Nur Notizen mit allen diesen Tags
    pub tags: Option<Vec<String>>,
    /// Max. Treffer (Standard 10, höchstens 50)
    pub limit: Option<u32>,
    /// Auch abgelaufenes Agent-Wissen zurückgeben (Standard: false)
    pub include_expired: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Recall {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Worum es im Gespräch gerade geht, in eigenen Worten (ein paar Sätze reichen)
    pub context: String,
    /// Max. Einträge (Standard 8, höchstens 20)
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetNote {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Notiz-ID oder voller Pfad wie "Inbox/Idee.md"
    pub note: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateNote {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    pub title: String,
    /// Inhalt in Markdown
    #[serde(default)]
    pub body_md: String,
    /// Voller Pfad ("Projekte/Plan.md") oder Ordner mit "/" am Ende ("Projekte/").
    /// Ohne Angabe landet die Notiz in "Inbox/".
    pub path: Option<String>,
    pub tags: Option<Vec<String>>,
    /// Erwähnte Personen, Orte, Projekte, Konzepte
    pub entities: Option<Vec<Entity>>,
    /// Verwandte Notizen (ID oder Pfad)
    pub links: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateNote {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    pub id: String,
    /// Erwartete aktuelle Version (aus get_note); bei Abweichung Konflikt statt Überschreiben
    pub version: Option<i64>,
    pub title: Option<String>,
    /// Ersetzt den ganzen Inhalt
    pub body_md: Option<String>,
    /// Neuer voller Pfad (verschiebt die Notiz)
    pub path: Option<String>,
    /// Ersetzt alle Tags
    pub tags: Option<Vec<String>>,
    /// Ersetzt die erwähnten Entitäten
    pub entities: Option<Vec<Entity>>,
    /// Ergänzt Verknüpfungen zu Notizen (ID oder Pfad)
    pub links: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveNote {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    pub id: String,
    /// Neuer voller Pfad, z. B. "Archiv/Alt.md"
    pub path: String,
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ById {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    pub id: String,
    /// Erwartete aktuelle Version (optional)
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListFolder {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Ordner, z. B. "Projekte"; leer = oberste Ebene
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddKnowledge {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Ein Fakt, eine Vorliebe, eine Referenz oder eine Zusammenfassung, eigenständig
    /// verständlich formuliert
    pub content: String,
    pub kind: Option<Kind>,
    /// Betroffene Entitäten
    pub entities: Option<Vec<Entity>>,
    /// Wie sicher (0 bis 1)
    pub confidence: Option<f64>,
    /// Woher das Wissen stammt (URL, Gespräch, Notiz-ID)
    pub source_ref: Option<String>,
    /// Kontext, z. B. "arbeit", "privat"
    pub scope: Option<String>,
    /// Auch anlegen, wenn es schon einen fast gleichen Eintrag gibt (Standard: nein,
    /// dann kommt der vorhandene Eintrag mit `duplicate` zurück)
    pub allow_duplicate: Option<bool>,
    /// Gültig ab (Unix-Millisekunden, optional)
    pub valid_from: Option<i64>,
    /// Gültig bis (Unix-Millisekunden, optional)
    pub valid_to: Option<i64>,
    /// ID eines alten Eintrags, der durch diesen neuen Fakt abgelöst wird (z. B. "019...")
    pub supersedes: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateKnowledge {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    pub id: String,
    pub version: Option<i64>,
    pub content: Option<String>,
    pub kind: Option<Kind>,
    pub confidence: Option<f64>,
    pub source_ref: Option<String>,
    pub scope: Option<String>,
    /// Gültig ab (Unix-Millisekunden)
    pub valid_from: Option<i64>,
    /// Ende der Gültigkeit (Unix-Millisekunden); beendet einen Fakt ohne Löschen
    pub valid_to: Option<i64>,
    /// Ersetzt die betroffenen Entitäten
    pub entities: Option<Vec<Entity>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetEntity {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name (auch Alias) oder ID
    pub name_or_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteEntity {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name (auch Alias) oder ID
    pub name_or_id: String,
    /// Auch löschen, wenn die Entität noch Verknüpfungen hat (diese werden entfernt)
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CleanupOrphans {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Nur auflisten statt löschen (Standard: true)
    #[serde(default = "yes")]
    pub dry_run: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Link {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Quelle: ID (Notiz, Wissen, Entität), Notizpfad ("….md") oder Entitätsname
    pub src: String,
    /// Ziel, wie src
    pub dst: String,
    /// Beziehung in snake_case, z. B. works_on, lives_in, part_of, about
    pub relation: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ShortestPath {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Startknoten: UUID, Entitätsname/-alias, Notiztitel/-pfad oder Wissensanfang
    pub src: String,
    /// Zielknoten, wie src
    pub dst: String,
    /// Max. Schritte (Standard 6, höchstens 10)
    pub max_depth: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExplainNode {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Knoten: UUID, Entitätsname/-alias, Notiztitel/-pfad oder Wissensanfang
    pub id_or_name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Affected {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Ausgangsknoten: UUID, Entitätsname/-alias, Notiztitel/-pfad oder Wissensanfang
    pub seed: String,
    /// Max. Schichttiefe (Standard 2, höchstens 5)
    pub max_depth: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImportCodeRepo {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// GitHub-Repo: `owner/repo` oder `https://github.com/owner/repo`
    pub repo: String,
    /// Name des Graphen (Standard: Repo-Name)
    pub name: Option<String>,
    /// Optionale Projekt-Entität für die about-Kante
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteCodeGraph {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name oder ID des Code-Graphen (aus list_code_graphs)
    pub graph: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CodeExplain {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name oder ID des importierten Code-Graphen (aus list_code_graphs)
    pub graph: String,
    /// Symbol-Key oder -Name (exakt -> Präfix -> Teilstring)
    pub symbol: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CodePath {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name oder ID des importierten Code-Graphen
    pub graph: String,
    /// Start-Symbol (Key oder Name)
    pub src: String,
    /// Ziel-Symbol (Key oder Name)
    pub dst: String,
    /// Max. Schritte (Standard 6, höchstens 10)
    pub max_depth: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CodeAffected {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Name oder ID des importierten Code-Graphen
    pub graph: String,
    /// Ausgangs-Symbol (Key oder Name)
    pub symbol: String,
    /// Max. Schichttiefe (Standard 2, höchstens 5)
    pub max_depth: Option<u8>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetSettings {
    /// true: zusätzlich den Katalog aller Schlüssel (Typ, Standard, Grenzen, Erklärung) liefern.
    /// Vor der ersten Änderung einmal mit true lesen.
    pub schema: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateSettings {
    /// Erwartete aktuelle Version (aus get_settings); bei Abweichung Konflikt statt Überschreiben
    pub version: Option<i64>,
    /// Schlüssel → neuer Wert, z. B. {"graph.physics.gravity": 0.1, "graph.colors.topics": ["#ff8800", "#00aaff"]}
    pub set: Option<serde_json::Map<String, serde_json::Value>>,
    /// Schlüssel oder Sektionen (z. B. "graph.physics") auf Standard zurücksetzen; "*" = alles
    pub reset: Option<Vec<String>>,
    /// Ganze TOML-Datei ersetzen (nur wenn ausdrücklich gewünscht; nicht zusammen mit set/reset)
    pub toml: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FolderPathParam {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Ordnerpfad, z. B. "Projekte/Blossom"
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveFolder {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Bisheriger Ordnerpfad
    pub from: String,
    /// Neuer Ordnerpfad (Umbenennen oder Verschieben); Inhalte werden mit einem
    /// bestehenden Ziel zusammengeführt
    pub to: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SuggestTarget {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Text des geplanten Eintrags.
    pub text: String,
    pub title: Option<String>,
}

/// Ziel eines Eintrags: genau eine Form.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct TargetParam {
    /// ID eines vorhandenen Themas.
    pub topic: Option<String>,
    /// ID des Felds (ein Wort wie "arbeit"); allein heißt: direkt ins Feld.
    pub field: Option<String>,
    /// Mit `field`: Name eines Themas, das benutzt oder angelegt wird.
    pub new_topic: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AssignItemParam {
    /// "note" oder "knowledge"
    pub kind: String,
    pub id: String,
    /// Erwartete Version aus dem Lesen; bei Abweichung Konflikt, nichts wird geändert.
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListUnassigned {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Einträge pro Seite (Standard und Höchstwert wie in der Oberfläche).
    pub limit: Option<u32>,
    /// `next_cursor` der vorigen Seite.
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AssignEntries {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Bis zu 200 Einträge.
    pub items: Vec<AssignItemParam>,
    /// Ziel für alle; ohne Angabe werden die Einträge gelöst (nicht zugeordnet).
    pub target: Option<TargetParam>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateTopic {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// ID oder Name des Themas.
    pub topic: String,
    /// Feld, in dem das Thema heute liegt; nötig, wenn der Name in mehreren Feldern vorkommt.
    pub in_field: Option<String>,
    pub name: Option<String>,
    /// Neues Feld; alle Einträge ziehen mit.
    pub field: Option<String>,
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MergeTopics {
    /// Team-Workspace (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche.
    pub workspace: Option<String>,
    /// Thema, das verschwindet (ID oder Name).
    pub from: String,
    /// Thema, das alles übernimmt (ID oder Name).
    pub into: String,
    pub from_field: Option<String>,
    pub into_field: Option<String>,
    pub version: Option<i64>,
}

/// Alle Tools für verbundene Instanzen: `workspace` ist Pflicht und kommt aus `list_workspaces`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoteSearch {
    /// Ein Eintrag mit `kind: remote` aus `list_workspaces`, z. B. "remote:<id>/<team>".
    pub workspace: String,
    /// Suchbegriffe (höchstens 200 Zeichen)
    pub query: String,
    /// Max. Treffer (Standard 5, höchstens 10)
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoteGetNote {
    /// Ein Eintrag mit `kind: remote` aus `list_workspaces`.
    pub workspace: String,
    /// Notiz-ID
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoteCreateNote {
    /// Ein Eintrag mit `kind: remote` aus `list_workspaces`.
    pub workspace: String,
    pub title: String,
    /// Inhalt in Markdown (höchstens 64 KiB)
    #[serde(default)]
    pub body_md: String,
    pub path: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoteUpdateNote {
    /// Ein Eintrag mit `kind: remote` aus `list_workspaces`.
    pub workspace: String,
    pub id: String,
    /// Erwartete aktuelle Version (aus remote_get_note); bei Abweichung Konflikt
    pub version: Option<i64>,
    pub title: Option<String>,
    /// Ersetzt den ganzen Inhalt
    pub body_md: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShareKindParam {
    Note,
    Knowledge,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShareModeParam {
    Copy,
    Move,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProposeShare {
    /// Quelle: Team (ID oder Slug) aus `list_workspaces`; ohne Angabe der persönliche Workspace.
    pub from: Option<String>,
    /// Ziel: Team (ID oder Slug) aus `list_workspaces`.
    pub to: String,
    /// `note` oder `knowledge`.
    pub kind: ShareKindParam,
    /// ID des Eintrags in der Quelle.
    pub id: String,
    /// `copy` (Standard, das Original bleibt) oder `move`.
    pub mode: Option<ShareModeParam>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Inbox {
    /// Team (ID oder Slug) aus `list_workspaces`. Threads gibt es nur in Teams.
    pub workspace: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetThread {
    /// Team (ID oder Slug) aus `list_workspaces`.
    pub workspace: String,
    /// Thread-ID aus `inbox`.
    pub thread: String,
    /// Nur Nachrichten nach diesem Zeitpunkt (Unix-Millisekunden, `created_at`), für lange Threads.
    pub since: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostMessage {
    /// Team (ID oder Slug) aus `list_workspaces`.
    pub workspace: String,
    /// Thread-ID aus `inbox`.
    pub thread: String,
    /// Deine Antwort als Markdown (höchstens 20000 Zeichen).
    pub body_md: String,
    /// Optional: ID der Nachricht, auf die du antwortest.
    pub reply_to: Option<String>,
}
