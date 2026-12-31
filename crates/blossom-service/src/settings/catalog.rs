//! Katalog aller Einstellungen (ADR 0012): einzige Quelle für Schlüssel, Standardwerte,
//! Grenzen und Beschreibungen. Validierung, Schema-Endpunkt, MCP-Tool und die
//! Einstellungsseite leiten sich hiervon ab. Neue Einstellung = neue Zeile hier.
//!
//! Standardwerte entsprechen dem Stand der Webapp vor ADR 0012 (Nebula, Spec §14).

/// Art und Grenzen eines Werts.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// Kommazahl in `[min, max]`; `step` ist ein Vorschlag für Schieberegler.
    Number {
        default: f64,
        min: f64,
        max: f64,
        step: f64,
    },
    /// Ganzzahl in `[min, max]`.
    Integer {
        default: i64,
        min: i64,
        max: i64,
    },
    Bool(bool),
    /// Farbe `#rrggbb` oder `#rrggbbaa`.
    Color(&'static str),
    /// Liste von Farben (z. B. Themen-Palette).
    Palette {
        default: &'static [&'static str],
        min_items: usize,
        max_items: usize,
    },
    /// Einer von festen Werten.
    Choice {
        default: &'static str,
        options: &'static [&'static str],
    },
    /// Farbe `#rrggbb` oder `oklch(L C H)` (L 0 bis 1 oder in %, C 0 bis 0.4, H 0 bis 360).
    AnyColor(&'static str),
    /// Uhrzeit `HH:MM`.
    Time(&'static str),
    /// Kurve wie `cubic-bezier`: vier Zahlen, x von 0 bis 1, y von -1 bis 2.
    Curve([f64; 4]),
    /// Schrift: einer der Namen oder `upload:<id>`.
    FontRef {
        default: &'static str,
        options: &'static [&'static str],
    },
    /// Freier Text ohne Steuerzeichen, z. B. CSS-Schriftfamilie.
    Text {
        default: &'static str,
        max_len: usize,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    /// Voller Schlüssel, z. B. `graph.physics.gravity`; der Teil vor dem letzten Punkt ist die Sektion.
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    /// Gehört zur neuen Oberfläche (ADR 0026); im Schema nur auf Anfrage.
    pub neu: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Section {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

/// Formen für 3D-Knoten (three.js-Geometrien).
pub const SHAPES: &[&str] = &[
    "sphere",
    "box",
    "tetrahedron",
    "octahedron",
    "dodecahedron",
    "icosahedron",
    "cone",
    "cylinder",
    "torus",
];

const fn num(default: f64, min: f64, max: f64, step: f64) -> Kind {
    Kind::Number {
        default,
        min,
        max,
        step,
    }
}

const fn int(default: i64, min: i64, max: i64) -> Kind {
    Kind::Integer { default, min, max }
}

const fn shape(default: &'static str) -> Kind {
    Kind::Choice {
        default,
        options: SHAPES,
    }
}

const fn choice(default: &'static str, options: &'static [&'static str]) -> Kind {
    Kind::Choice { default, options }
}

const EASE: [f64; 4] = [0.25, 1.0, 0.5, 1.0];

const fn f(key: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Field {
    Field {
        key,
        label,
        help,
        kind,
        neu: false,
    }
}

/// Schlüssel der neuen Oberfläche (docs/neu/konfiguration.md).
const fn neu(key: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Field {
    Field {
        neu: true,
        ..f(key, label, help, kind)
    }
}

pub const SECTIONS: &[Section] = &[
    Section {
        key: "graph.physics",
        label: "Graph: Physik",
        help: "Kräfte des Layouts im Web Worker.",
    },
    Section {
        key: "graph.topics",
        label: "Graph: Themen-Anordnung",
        help: "Wo die Themen-Wolken liegen und wie groß sie werden.",
    },
    Section {
        key: "graph.nodes",
        label: "Graph: Knoten",
        help: "Größe, Farbe, Leuchten und Transparenz der Knoten.",
    },
    Section {
        key: "graph.shapes",
        label: "Graph: Formen",
        help: "3D-Form je Knotentyp im Hauptgraph.",
    },
    Section {
        key: "graph.links",
        label: "Graph: Kanten",
        help: "Farben je Relation, Transparenz und Hervorhebung.",
    },
    Section {
        key: "graph.clouds",
        label: "Graph: Wolken",
        help: "Nebula-Wolken der Themen und Gasfäden zwischen verlinkten Themen.",
    },
    Section {
        key: "graph.labels",
        label: "Graph: Beschriftung",
        help: "Schrift und Farben der Themen-Labels im Graph.",
    },
    Section {
        key: "graph.colors",
        label: "Graph: Farben",
        help: "Themen-Palette und gedämpfte Farbe.",
    },
    Section {
        key: "graph.interaction",
        label: "Graph: Bedienung",
        help: "Kamera, Animationen und wie weit Antippen hervorhebt.",
    },
    Section {
        key: "code.shapes",
        label: "Code-Graph: Formen",
        help: "3D-Form je Symbolart im Code-Graph.",
    },
    Section {
        key: "ui",
        label: "Neue Oberfläche",
        help: "Oberfläche mit Feldern unter /neu.",
    },
    Section {
        key: "ui.filing",
        label: "Einsortieren",
        help: "Wohin neue Einträge kommen.",
    },
    Section {
        key: "ui.time",
        label: "Tageszeit",
        help: "Wann Tag und Abend gelten und wann es dunkel wird.",
    },
    Section {
        key: "ui.fonts",
        label: "Schriften",
        help: "Schriften der neuen Oberfläche.",
    },
    Section {
        key: "ui.motion",
        label: "Bewegung",
        help: "Tempo und Verringerung der Bewegung.",
    },
    Section {
        key: "ui.motion.open",
        label: "Bewegung: open",
        help: "Feld, Leiste oder Einstellungen öffnen.",
    },
    Section {
        key: "ui.motion.close",
        label: "Bewegung: close",
        help: "Zurück zum Start.",
    },
    Section {
        key: "ui.motion.search_morph",
        label: "Bewegung: search_morph",
        help: "Felder ordnen sich beim Tippen um.",
    },
    Section {
        key: "ui.motion.release",
        label: "Bewegung: release",
        help: "Punkt nach dem Ziehen loslassen.",
    },
    Section {
        key: "ui.motion.drag_follow",
        label: "Bewegung: drag_follow",
        help: "Namen folgen dem gezogenen Punkt.",
    },
    Section {
        key: "ui.motion.grow",
        label: "Bewegung: grow",
        help: "Feld unter der Maus wächst.",
    },
    Section {
        key: "ui.motion.text",
        label: "Bewegung: text",
        help: "Text blendet ein.",
    },
    Section {
        key: "ui.motion.dot_pulse",
        label: "Bewegung: dot_pulse",
        help: "Strich im Punkt blinkt, 0 = aus.",
    },
    Section {
        key: "ui.colors",
        label: "Oberfläche: Farben",
        help: "Farben der Webapp und der Android-App.",
    },
    Section {
        key: "ui.font",
        label: "Oberfläche: Schrift",
        help: "Schriften und Grundgröße der Oberfläche.",
    },
    Section {
        key: "editor",
        label: "Editor",
        help: "Notiz-Editor.",
    },
];

pub const FIELDS: &[Field] = &[
    // ---- graph.physics ------------------------------------------------------
    f(
        "graph.physics.gravity",
        "Schwerkraft (Thema)",
        "Zug jedes Knotens zum Ankerpunkt seines Themas. Mehr = kompaktere Wolken.",
        num(0.06, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.physics.gravity_unclustered",
        "Schwerkraft (ohne Thema)",
        "Zug von Knoten ohne Thema zur Mitte.",
        num(0.03, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.physics.center",
        "Zentrieren",
        "Ob der Schwerpunkt des ganzen Graphs in der Mitte gehalten wird.",
        Kind::Bool(true),
    ),
    f(
        "graph.physics.repulsion",
        "Abstoßung",
        "Wie stark sich Knoten gegenseitig wegdrücken (d3 manyBody, negativ angewendet).",
        num(25.0, 0.0, 500.0, 1.0),
    ),
    f(
        "graph.physics.repulsion_max_distance",
        "Reichweite der Abstoßung",
        "Ab diesem Abstand stoßen sich Knoten nicht mehr ab.",
        num(400.0, 10.0, 5000.0, 10.0),
    ),
    f(
        "graph.physics.repulsion_theta",
        "Genauigkeit der Abstoßung",
        "Barnes-Hut-Theta: kleiner = genauer, aber langsamer.",
        num(1.2, 0.3, 2.0, 0.05),
    ),
    f(
        "graph.physics.link_distance",
        "Kantenlänge",
        "Grundlänge einer Kante innerhalb eines Themas.",
        num(20.0, 1.0, 300.0, 1.0),
    ),
    f(
        "graph.physics.link_distance_weak",
        "Zusatzlänge schwacher Kanten",
        "Schwache Kanten (Gewicht 0) werden um so viel länger; starke (Gewicht 1) gar nicht.",
        num(30.0, 0.0, 300.0, 1.0),
    ),
    f(
        "graph.physics.elasticity",
        "Elastizität",
        "Grund-Federkraft einer Kante. Mehr = straffer.",
        num(0.3, 0.0, 2.0, 0.01),
    ),
    f(
        "graph.physics.elasticity_weight",
        "Elastizität nach Gewicht",
        "Zusätzliche Federkraft für starke Kanten (mal Gewicht).",
        num(0.5, 0.0, 2.0, 0.01),
    ),
    f(
        "graph.physics.cross_link_distance",
        "Kantenlänge zwischen Themen",
        "Länge von Kanten, die zwei Themen verbinden.",
        num(120.0, 1.0, 1000.0, 1.0),
    ),
    f(
        "graph.physics.cross_link_elasticity",
        "Elastizität zwischen Themen",
        "Federkraft von Kanten zwischen Themen; klein, damit die Wolken nicht aneinander kleben.",
        num(0.01, 0.0, 1.0, 0.005),
    ),
    f(
        "graph.physics.cluster_cohesion",
        "Zusammenhalt der Themen",
        "Zug jedes Knotens zum Schwerpunkt seines Themas.",
        num(0.1, 0.0, 2.0, 0.01),
    ),
    f(
        "graph.physics.damping",
        "Dämpfung",
        "Geschwindigkeitsverlust pro Schritt (d3 velocityDecay). Mehr = ruhiger, weniger = schwungvoller.",
        num(0.4, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.physics.cooling",
        "Abkühlung",
        "Wie schnell das Layout zur Ruhe kommt (d3 alphaDecay). Mehr = schneller fertig, weniger = genauer.",
        num(0.0228, 0.001, 0.2, 0.001),
    ),
    f(
        "graph.physics.cooling_large",
        "Abkühlung großer Graphen",
        "alphaDecay für Graphen über `large_graph_nodes` Knoten.",
        num(0.05, 0.001, 0.2, 0.001),
    ),
    f(
        "graph.physics.large_graph_nodes",
        "Großer Graph ab",
        "Ab so vielen Knoten gilt `cooling_large`.",
        int(2000, 100, 100_000),
    ),
    // ---- graph.topics -------------------------------------------------------
    f(
        "graph.topics.layout",
        "Anordnung der Wolken",
        "Wie Themen-Wolken zueinander liegen: `connections` zieht verbundene Themen zusammen und stößt unverbundene ab, `ring` legt sie fest auf Ring oder Kugel.",
        Kind::Choice {
            default: "connections",
            options: &["connections", "ring"],
        },
    ),
    f(
        "graph.topics.spacing",
        "Abstand der Themen",
        "Faktor auf den Abstand der Themen-Ankerpunkte. Mehr = Wolken weiter auseinander.",
        num(1.0, 0.1, 5.0, 0.05),
    ),
    f(
        "graph.topics.attraction",
        "Anziehung verbundener Wolken",
        "Wie stark gemeinsame Kanten zwischen Themen die Wolken zusammenziehen (nur bei `connections`).",
        num(1.0, 0.0, 3.0, 0.05),
    ),
    f(
        "graph.topics.repulsion",
        "Abstoßung der Wolken",
        "Wie stark sich Themen-Wolken gegenseitig abstoßen (nur bei `connections`).",
        num(1.0, 0.0, 5.0, 0.05),
    ),
    f(
        "graph.topics.iterations",
        "Simulationsschritte (Wolken)",
        "Anzahl der Schritte für das Wolken-Layout (nur bei `connections`).",
        int(300, 50, 1000),
    ),
    f(
        "graph.topics.cloud_size_base",
        "Wolkengröße (Grund)",
        "Radius einer Themen-Wolke: Grund + Faktor × √Knotenzahl.",
        num(15.0, 0.0, 200.0, 1.0),
    ),
    f(
        "graph.topics.cloud_size_per_node",
        "Wolkengröße (Faktor)",
        "Wachstum des Wolkenradius mit √Knotenzahl.",
        num(10.0, 0.0, 100.0, 0.5),
    ),
    f(
        "graph.topics.stretch_x",
        "Streckung waagrecht",
        "Streckung der Anordnung in x-Richtung.",
        num(0.8, 0.1, 3.0, 0.05),
    ),
    f(
        "graph.topics.stretch_y",
        "Streckung senkrecht",
        "Streckung in y-Richtung (hochkant fürs Handy).",
        num(1.25, 0.1, 3.0, 0.05),
    ),
    f(
        "graph.topics.ring_max",
        "Ring bis Themen",
        "Bis zu so vielen Themen liegen sie auf einem Ring, darüber auf einer Kugel.",
        int(6, 1, 50),
    ),
    f(
        "graph.topics.root",
        "Root-Knoten (Mitte)",
        "Name der Entität, die fest in der Mitte liegt; die Themen ordnen sich darum, ohne sie zu überdecken. Leer = die Entität mit deinem Namen aus dem Konto.",
        Kind::Text {
            default: "",
            max_len: 200,
        },
    ),
    f(
        "graph.topics.groups",
        "Hauptgruppen",
        "Kommagetrennte Wörter (z. B. Arbeit, Projekte, Gaming, Privat). Jedes Thema wird dem semantisch nächsten Wort zugeordnet und unter ihm gruppiert; was zu keinem passt, bleibt einzeln. part_of vom Agenten hat Vorrang. Leer = automatische Gruppierung nach Verbindungen.",
        Kind::Text {
            default: "",
            max_len: 400,
        },
    ),
    // ---- graph.nodes --------------------------------------------------------
    f(
        "graph.nodes.size_base",
        "Knotengröße (Grund)",
        "Größe = Grund + Faktor × √Grad.",
        num(1.6, 0.1, 20.0, 0.1),
    ),
    f(
        "graph.nodes.size_per_degree",
        "Knotengröße (Faktor)",
        "Wachstum mit √Grad (Anzahl Kanten).",
        num(0.7, 0.0, 10.0, 0.05),
    ),
    f(
        "graph.nodes.color",
        "Knotenfarbe",
        "Grundfarbe der Knoten.",
        Kind::Color("#fbd3e0"),
    ),
    f(
        "graph.nodes.color_selected",
        "Farbe ausgewählt",
        "Farbe des angetippten Knotens.",
        Kind::Color("#ffffff"),
    ),
    f(
        "graph.nodes.opacity",
        "Deckkraft",
        "Deckkraft im Normalzustand.",
        num(0.8, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.nodes.opacity_highlight",
        "Deckkraft hervorgehoben",
        "Deckkraft hervorgehobener Knoten.",
        num(1.0, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.nodes.opacity_dim",
        "Deckkraft gedimmt",
        "Deckkraft der übrigen Knoten, während etwas ausgewählt ist.",
        num(0.12, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.nodes.glow",
        "Leuchten",
        "Eigenleuchten (emissiveIntensity) im Normalzustand.",
        num(0.35, 0.0, 3.0, 0.05),
    ),
    f(
        "graph.nodes.glow_highlight",
        "Leuchten hervorgehoben",
        "Eigenleuchten hervorgehobener Knoten.",
        num(0.8, 0.0, 3.0, 0.05),
    ),
    f(
        "graph.nodes.glow_dim",
        "Leuchten gedimmt",
        "Eigenleuchten gedimmter Knoten.",
        num(0.15, 0.0, 3.0, 0.05),
    ),
    f(
        "graph.nodes.scale_selected",
        "Vergrößerung ausgewählt",
        "Größenfaktor des angetippten Knotens.",
        num(1.3, 0.1, 5.0, 0.05),
    ),
    f(
        "graph.nodes.scale_highlight",
        "Vergrößerung hervorgehoben",
        "Größenfaktor hervorgehobener Nachbarn.",
        num(1.08, 0.1, 5.0, 0.01),
    ),
    f(
        "graph.nodes.scale_dim",
        "Verkleinerung gedimmt",
        "Größenfaktor gedimmter Knoten.",
        num(0.9, 0.1, 5.0, 0.01),
    ),
    // ---- graph.shapes -------------------------------------------------------
    f(
        "graph.shapes.note",
        "Notiz",
        "Form von Notizen.",
        shape("sphere"),
    ),
    f(
        "graph.shapes.knowledge",
        "Agent-Wissen",
        "Form von Agent-Wissen.",
        shape("octahedron"),
    ),
    f(
        "graph.shapes.entity",
        "Entität",
        "Form von Entitäten.",
        shape("tetrahedron"),
    ),
    f("graph.shapes.tag", "Tag", "Form von Tags.", shape("box")),
    f(
        "graph.shapes.code",
        "Code-Graph",
        "Form der Code-Graph-Knoten im Hauptgraph.",
        shape("dodecahedron"),
    ),
    // ---- graph.links --------------------------------------------------------
    f(
        "graph.links.color_links_to",
        "Farbe links_to",
        "Verlinkungen zwischen Notizen.",
        Kind::Color("#f28db2"),
    ),
    f(
        "graph.links.color_mentions",
        "Farbe mentions",
        "Erwähnungen von Entitäten.",
        Kind::Color("#ffd9a8"),
    ),
    f(
        "graph.links.color_similar",
        "Farbe similar",
        "Ähnlichkeit per Embedding.",
        Kind::Color("#8fc8ff"),
    ),
    f(
        "graph.links.color_tagged",
        "Farbe tagged",
        "Tag-Zuordnungen.",
        Kind::Color("#6f7387"),
    ),
    f(
        "graph.links.color_about",
        "Farbe about",
        "Code-Graph gehört zu Thema/Projekt.",
        Kind::Color("#7fd6a4"),
    ),
    f(
        "graph.links.color_other",
        "Farbe sonstige",
        "Alle übrigen Relationen.",
        Kind::Color("#b9bccb"),
    ),
    f(
        "graph.links.opacity",
        "Deckkraft",
        "Deckkraft der Kanten.",
        num(0.18, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.links.opacity_large",
        "Deckkraft großer Graphen",
        "Deckkraft der Kanten in großen Graphen.",
        num(0.1, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.links.width",
        "Breite",
        "Kantenbreite; 0 = Haarlinie.",
        num(0.0, 0.0, 5.0, 0.1),
    ),
    f(
        "graph.links.highlight_color",
        "Farbe hervorgehoben",
        "Farbe der Verbindungen des angetippten Knotens.",
        Kind::Color("#ffffff"),
    ),
    f(
        "graph.links.highlight_opacity",
        "Deckkraft hervorgehoben",
        "Deckkraft der hervorgehobenen Verbindungen.",
        num(0.92, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.links.highlight_width",
        "Breite hervorgehoben",
        "Breite der hervorgehobenen Verbindungen.",
        num(1.0, 0.0, 5.0, 0.1),
    ),
    // ---- graph.clouds -------------------------------------------------------
    f(
        "graph.clouds.enabled",
        "Wolken anzeigen",
        "Themen-Wolken (Nebula) zeichnen.",
        Kind::Bool(true),
    ),
    f(
        "graph.clouds.max_puffs",
        "Höchstzahl Puffs",
        "Obergrenze der Wolken-Sprites (Leistung!).",
        int(1500, 0, 5000),
    ),
    f(
        "graph.clouds.puff_size",
        "Puff-Größe",
        "Größe eines Wolken-Sprites.",
        num(80.0, 1.0, 500.0, 1.0),
    ),
    f(
        "graph.clouds.puff_opacity",
        "Puff-Deckkraft",
        "Deckkraft der Wolken.",
        num(0.15, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.clouds.puff_opacity_dim",
        "Puff-Deckkraft gedimmt",
        "Deckkraft der Wolken, während etwas ausgewählt ist.",
        num(0.03, 0.0, 1.0, 0.01),
    ),
    f(
        "graph.clouds.threads",
        "Gasfäden anzeigen",
        "Gasfäden zwischen verlinkten Themen zeichnen.",
        Kind::Bool(true),
    ),
    f(
        "graph.clouds.thread_opacity",
        "Gasfaden-Deckkraft",
        "Maximale Deckkraft eines Gasfadens.",
        num(0.12, 0.0, 1.0, 0.01),
    ),
    // ---- graph.labels -------------------------------------------------------
    f(
        "graph.labels.enabled",
        "Themen-Labels anzeigen",
        "Themennamen als Pill-Label in den Wolken.",
        Kind::Bool(true),
    ),
    f(
        "graph.labels.font",
        "Schrift",
        "CSS-Schriftfamilie der Labels.",
        Kind::Text {
            default: "system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif",
            max_len: 200,
        },
    ),
    f(
        "graph.labels.font_weight",
        "Schriftstärke",
        "100 (dünn) bis 900 (fett).",
        int(600, 100, 900),
    ),
    f(
        "graph.labels.max_px",
        "Maximale Größe",
        "Größte Label-Höhe auf dem Bildschirm in Pixeln.",
        num(40.0, 4.0, 200.0, 1.0),
    ),
    f(
        "graph.labels.text_color",
        "Textfarbe",
        "Farbe der Label-Schrift.",
        Kind::Color("#f5f7fc"),
    ),
    f(
        "graph.labels.background",
        "Hintergrund",
        "Farbe der Pill hinter dem Text (mit Alpha).",
        Kind::Color("#0d0f15e0"),
    ),
    // ---- graph.colors -------------------------------------------------------
    f(
        "graph.colors.topics",
        "Themen-Palette",
        "Farben der Themen-Wolken, der Reihe nach vergeben (wiederholt sich).",
        Kind::Palette {
            default: &[
                "#f28db2", "#9d8cf2", "#5ec8d8", "#f2b880", "#7fd6a4", "#e86f8f", "#8fb8f2",
                "#d9a0e8",
            ],
            min_items: 1,
            max_items: 32,
        },
    ),
    f(
        "graph.colors.muted",
        "Gedämpft",
        "Farbe für Knoten ohne Thema.",
        Kind::Color("#4a4f63"),
    ),
    f(
        "graph.colors.background",
        "Hintergrund",
        "Hintergrund hinter dem Graph.",
        Kind::Color("#0d0f15"),
    ),
    // ---- graph.interaction --------------------------------------------------
    f(
        "graph.interaction.focus_ms",
        "Zoom-Dauer",
        "Dauer der Kamerafahrt beim Antippen in ms.",
        int(650, 0, 5000),
    ),
    f(
        "graph.interaction.fit_ms",
        "Einpassen-Dauer",
        "Dauer von „Ansicht zentrieren“ in ms.",
        int(600, 0, 5000),
    ),
    f(
        "graph.interaction.focus_distance_min",
        "Fokus-Abstand min",
        "Kleinster Kameraabstand beim Antippen.",
        num(95.0, 5.0, 2000.0, 5.0),
    ),
    f(
        "graph.interaction.focus_distance_max",
        "Fokus-Abstand max",
        "Größter Kameraabstand beim Antippen.",
        num(165.0, 5.0, 2000.0, 5.0),
    ),
    f(
        "graph.interaction.highlight_depth",
        "Hervorhebung: Schritte",
        "Wie viele Schritte vom angetippten Knoten hervorgehoben werden (0 = nur der Knoten).",
        int(2, 0, 3),
    ),
    f(
        "graph.interaction.highlight_similar",
        "Hervorhebung: similar-Nachbarn",
        "So viele stärkste `similar`-Nachbarn im selben Thema werden mit hervorgehoben.",
        int(2, 0, 20),
    ),
    f(
        "graph.interaction.hub_limit",
        "Hervorhebung: Hub-Grenze",
        "Über Entitäten mit höchstens so vielen Kanten geht die Hervorhebung weiter.",
        int(6, 1, 1000),
    ),
    f(
        "graph.interaction.max_nodes",
        "Max. Nodes (Desktop)",
        "Höchstzahl Knoten, die der Graph auf Desktop lädt (nach Grad gefiltert).",
        int(50_000, 100, 50_000),
    ),
    f(
        "graph.interaction.max_nodes_mobile",
        "Max. Nodes (Handy)",
        "Höchstzahl Knoten auf schmalem Viewport oder Touch-Geräten.",
        int(20_000, 100, 50_000),
    ),
    // ---- code.shapes --------------------------------------------------------
    f(
        "code.shapes.file",
        "Datei",
        "Form von `file`.",
        shape("box"),
    ),
    f(
        "code.shapes.class",
        "Klasse/Struct",
        "Form von `class` und `struct`.",
        shape("octahedron"),
    ),
    f(
        "code.shapes.function",
        "Funktion/Methode",
        "Form von `function` und `method`.",
        shape("sphere"),
    ),
    f(
        "code.shapes.other",
        "Sonstige",
        "Form von `docs` und `other`.",
        shape("tetrahedron"),
    ),
    // ---- ui.colors ----------------------------------------------------------
    f(
        "ui.colors.accent",
        "Akzent",
        "Akzentfarbe für Knöpfe und Links.",
        Kind::Color("#f28db2"),
    ),
    f(
        "ui.colors.accent_soft",
        "Akzent hell",
        "Helle Akzentfarbe.",
        Kind::Color("#fbd3e0"),
    ),
    f(
        "ui.colors.background",
        "Hintergrund",
        "Seitenhintergrund.",
        Kind::Color("#0d0f15"),
    ),
    f(
        "ui.colors.surface",
        "Fläche",
        "Hintergrund für Seitenleiste und Karten.",
        Kind::Color("#161925"),
    ),
    f(
        "ui.colors.surface_2",
        "Fläche 2",
        "Hintergrund für Eingabefelder und Hover-Zustände.",
        Kind::Color("#1e2231"),
    ),
    f(
        "ui.colors.line",
        "Linien",
        "Rahmen und Trennlinien.",
        Kind::Color("#2c3144"),
    ),
    f(
        "ui.colors.text",
        "Text",
        "Haupttextfarbe.",
        Kind::Color("#e8e9f0"),
    ),
    f(
        "ui.colors.muted",
        "Text gedämpft",
        "Farbe für Nebentext.",
        Kind::Color("#9a9fb5"),
    ),
    f(
        "ui.colors.danger",
        "Fehler",
        "Farbe für Fehler und Löschaktionen.",
        Kind::Color("#ff7a85"),
    ),
    f(
        "ui.colors.warn",
        "Warnung",
        "Farbe für Warnungen.",
        Kind::Color("#ffd27a"),
    ),
    f(
        "ui.colors.ok",
        "OK",
        "Farbe für Erfolgsmeldungen.",
        Kind::Color("#8fe3b0"),
    ),
    // ---- ui (neue Oberfläche) -----------------------------------------------
    // ---- ui: Einstellungen der neuen Oberfläche (docs/neu/konfiguration.md) ----
    neu(
        "ui.side",
        "Seite des Punkts",
        "Seite des Punkts am Handy.",
        choice("right", &["right", "left"]),
    ),
    neu(
        "ui.colors.dot",
        "Punkt",
        "Farbe für Punkt, Leiste, Getipptes und Befehle.",
        Kind::AnyColor("#0a0a0a"),
    ),
    neu(
        "ui.colors.dot_dark",
        "Punkt (dunkel)",
        "Wie `dot`, im dunklen Modus.",
        Kind::AnyColor("#f4f1ea"),
    ),
    neu(
        "ui.colors.new",
        "Neu",
        "Farbe der Markierung für Neues.",
        Kind::AnyColor("#ffffff"),
    ),
    neu(
        "ui.colors.new_dark",
        "Neu (dunkel)",
        "Wie `new`, im dunklen Modus.",
        Kind::AnyColor("#f4f1ea"),
    ),
    neu(
        "ui.colors.settings",
        "Einstellungen",
        "Farbe der Einstellungen.",
        Kind::AnyColor("#0a0a0a"),
    ),
    neu(
        "ui.colors.calm",
        "Ruhe",
        "0 bis 100 %: wie viel ruhiger große Flächen werden.",
        int(100, 0, 100),
    ),
    neu(
        "ui.fields_auto",
        "Felder aus dem Inhalt",
        "Blossom legt Felder aus dem Inhalt an und entfernt von ihm angelegte, wenn sie leer werden. Felder, die du selbst anlegst oder änderst, bleiben unangetastet.",
        Kind::Bool(true),
    ),
    neu(
        "ui.fields_reshape",
        "Felder umbauen",
        "Blossom legt ähnliche Felder zusammen, teilt ein zu großes Feld und löst ein kaum genutztes auf. Gilt nur, wenn „Felder aus dem Inhalt“ an ist. Ein Feld mit Schloss bleibt, wie es ist. Jeder Umbau steht im Protokoll und lässt sich zurücknehmen.",
        Kind::Bool(true),
    ),
    neu(
        "ui.filing.mode",
        "Einsortieren",
        "`auto`: Regel, Thema, Ähnlichkeit. `unsure`: Ähnlichkeit nur ab 0,9. `ask`: nur feste Regeln.",
        choice("auto", &["auto", "unsure", "ask"]),
    ),
    neu(
        "ui.filing.learn",
        "Aus Zuordnungen lernen",
        "Selbst zugeordnete Einträge zählen für Vorschläge als Beispiele.",
        Kind::Bool(true),
    ),
    neu(
        "ui.time.day_from",
        "Tag ab",
        "Beginn des Tags, `HH:MM`, Ortszeit des Geräts.",
        Kind::Time("07:00"),
    ),
    neu(
        "ui.time.evening_from",
        "Abend ab",
        "Beginn des Abends, `HH:MM`, anders als `day_from`.",
        Kind::Time("20:00"),
    ),
    neu(
        "ui.time.dark",
        "Dunkel",
        "Wann die Farben dunkel sind.",
        choice("evening", &["evening", "system", "always", "never"]),
    ),
    neu(
        "ui.fonts.heading",
        "Überschriften",
        "Schrift der Überschriften.",
        Kind::FontRef {
            default: "heros",
            options: &[
                "heros",
                "helvetica",
                "archivo",
                "anybody",
                "atkinson",
                "literata",
            ],
        },
    ),
    neu(
        "ui.fonts.body",
        "Text",
        "Schrift des Texts.",
        Kind::FontRef {
            default: "atkinson",
            options: &["atkinson", "literata"],
        },
    ),
    neu(
        "ui.fonts.code",
        "Code",
        "Schrift für Code.",
        Kind::FontRef {
            default: "atkinson-mono",
            options: &["atkinson-mono", "jetbrains-mono"],
        },
    ),
    neu(
        "ui.fonts.size",
        "Textgröße",
        "Textgröße in px bzw. sp.",
        int(18, 14, 26),
    ),
    neu(
        "ui.motion.reduce",
        "Bewegung verringern",
        "Folgt dem System oder ist an oder aus.",
        choice("system", &["system", "on", "off"]),
    ),
    neu(
        "ui.motion.speed",
        "Tempo",
        "Tempo für alles in Prozent (200 = halb so lang).",
        int(100, 25, 400),
    ),
    neu(
        "ui.motion.open.duration_ms",
        "open: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(640, 0, 3000),
    ),
    neu(
        "ui.motion.open.curve",
        "open: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.close.duration_ms",
        "close: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(640, 0, 3000),
    ),
    neu(
        "ui.motion.close.curve",
        "close: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.search_morph.duration_ms",
        "search_morph: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(380, 0, 3000),
    ),
    neu(
        "ui.motion.search_morph.curve",
        "search_morph: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.release.duration_ms",
        "release: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(420, 0, 3000),
    ),
    neu(
        "ui.motion.release.curve",
        "release: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.drag_follow.duration_ms",
        "drag_follow: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(120, 0, 3000),
    ),
    neu(
        "ui.motion.drag_follow.curve",
        "drag_follow: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.grow.duration_ms",
        "grow: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(260, 0, 3000),
    ),
    neu(
        "ui.motion.grow.curve",
        "grow: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve(EASE),
    ),
    neu(
        "ui.motion.grow.amount",
        "grow: Stärke",
        "Wie stark das Feld wächst, 0 bis 60 %.",
        int(16, 0, 60),
    ),
    neu(
        "ui.motion.text.duration_ms",
        "text: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(160, 0, 3000),
    ),
    neu(
        "ui.motion.text.curve",
        "text: Kurve",
        "Vier Zahlen wie `cubic-bezier`.",
        Kind::Curve([0.25, 0.1, 0.25, 1.0]),
    ),
    neu(
        "ui.motion.dot_pulse.duration_ms",
        "dot_pulse: Dauer",
        "Dauer in ms, geteilt durch `speed`.",
        int(1100, 0, 3000),
    ),
    // ---- ui.font ------------------------------------------------------------
    f(
        "ui.font.family",
        "Schrift",
        "Schriftfamilie der Oberfläche.",
        Kind::Text {
            default: "system-ui, -apple-system, \"Segoe UI\", sans-serif",
            max_len: 200,
        },
    ),
    f(
        "ui.font.size",
        "Schriftgröße",
        "Grundschriftgröße in Pixeln.",
        num(15.0, 10.0, 28.0, 0.5),
    ),
    f(
        "ui.font.mono",
        "Schrift (Code)",
        "Schriftfamilie für Code und Editor.",
        Kind::Text {
            default: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
            max_len: 200,
        },
    ),
    // ---- editor -------------------------------------------------------------
    f(
        "editor.font_size",
        "Schriftgröße",
        "Schriftgröße im Editor in Pixeln.",
        num(15.0, 10.0, 32.0, 0.5),
    ),
    f(
        "editor.line_wrap",
        "Zeilenumbruch",
        "Lange Zeilen umbrechen.",
        Kind::Bool(true),
    ),
    f(
        "editor.autosave_ms",
        "Autosave-Verzögerung",
        "Wartezeit nach dem Tippen bis zum Speichern in ms.",
        int(800, 200, 10_000),
    ),
];

pub fn field(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key)
}

pub fn section_of(key: &str) -> &str {
    key.rsplit_once('.').map_or("", |(s, _)| s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_unique_sections_known_defaults_valid() {
        let mut seen = std::collections::HashSet::new();
        for f in FIELDS {
            assert!(seen.insert(f.key), "duplicate key {}", f.key);
            let s = section_of(f.key);
            assert!(
                SECTIONS.iter().any(|x| x.key == s),
                "unknown section {s} for {}",
                f.key
            );
            match f.kind {
                Kind::Number {
                    default, min, max, ..
                } => assert!(min <= default && default <= max, "{}", f.key),
                Kind::Integer { default, min, max } => {
                    assert!(min <= default && default <= max, "{}", f.key)
                }
                Kind::Color(c) => assert!(super::super::is_color(c), "{}", f.key),
                Kind::Palette {
                    default,
                    min_items,
                    max_items,
                } => {
                    assert!((min_items..=max_items).contains(&default.len()));
                    assert!(default.iter().all(|c| super::super::is_color(c)));
                }
                Kind::Choice { default, options } => assert!(options.contains(&default)),
                Kind::Text { default, max_len } => assert!(default.len() <= max_len),
                Kind::Bool(_) => {}
                Kind::AnyColor(_) | Kind::Time(_) | Kind::Curve(_) | Kind::FontRef { .. } => {}
            }
        }
        for key in [
            "graph.topics.layout",
            "graph.topics.attraction",
            "graph.topics.repulsion",
            "graph.topics.iterations",
        ] {
            assert!(field(key).is_some(), "missing {key}");
        }
        // Kein Schlüssel darf Präfix eines anderen sein (Tabelle vs. Wert).
        for a in FIELDS {
            for b in FIELDS {
                assert!(
                    !b.key.starts_with(&format!("{}.", a.key)),
                    "{} / {}",
                    a.key,
                    b.key
                );
            }
        }
    }
}
