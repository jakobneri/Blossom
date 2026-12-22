use blossom_ingest::{SourceError, SourceKnowledge, SourceNote};
use std::io::{Cursor, Write};

use blossom_service::{
    ImportOptions, NoteQuery, Service, Store,
    domain::{Actor, NotePatch, Scope, Source},
    domain::{EntityRef, KnowledgeKind},
    open_snapshot, open_vault,
};

fn setup() -> (Service, Actor) {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    let actor = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::NotesRead, Scope::NotesWrite],
        rights: Default::default(),
    };
    (svc, actor)
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        w.start_file(*name, opts).unwrap();
        w.write_all(data.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn run(svc: &Service, a: &Actor, zip: &[u8], folder: &str) -> blossom_service::ImportReport {
    let opts = ImportOptions {
        folder: folder.into(),
    };
    let source = open_vault(zip).unwrap();
    let job = svc.create_import_job(a, "vault").unwrap();
    svc.run_import_job(a, job.id, source.as_ref(), &opts);
    let job = svc.get_import_job(a, job.id).unwrap();
    assert_eq!(job.status, "done", "{:?}", job.error);
    job.report.unwrap()
}

#[test]
fn import_is_repeatable_and_respects_local_changes() {
    let (svc, a) = setup();
    let v1 = zip_of(&[
        ("Vault/Idee.md", "---\ntags: [rust]\n---\nSiehe [[Plan]]"),
        ("Vault/Plan.md", "Plan v1"),
        ("Vault/.obsidian/x.json", "{}"),
        ("Vault/bild.png", "png"),
    ]);
    let opts = ImportOptions {
        folder: "Import".into(),
    };

    // Vorschau schreibt nichts.
    let preview = svc
        .preview_import(&a, open_vault(&v1).unwrap().as_ref(), &opts)
        .unwrap();
    assert!(preview.dry_run);
    assert_eq!((preview.total, preview.create), (2, 2));
    assert_eq!(
        (preview.attachments_skipped, preview.hidden_skipped),
        (1, 1)
    );
    assert!(
        svc.list_notes(&a, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );

    let r = run(&svc, &a, &v1, "Import");
    assert_eq!((r.create, r.failed), (2, 0));
    let notes = svc.list_notes(&a, &NoteQuery::default()).unwrap();
    assert_eq!(notes.len(), 2);
    let idee = svc.get_note_by_path(&a, "Import/Idee.md").unwrap();
    assert_eq!(idee.source, Source::Import);
    assert_eq!(idee.tags, ["rust"]);
    assert!(idee.body_md.contains("[[Plan]]"));

    // Zweiter Lauf: nichts Neues.
    let r = run(&svc, &a, &v1, "Import");
    assert_eq!((r.create, r.update, r.unchanged), (0, 0, 2));
    assert_eq!(svc.list_notes(&a, &NoteQuery::default()).unwrap().len(), 2);

    // Quelle ändert sich: Update. Lokal bearbeitete Notiz bleibt unberührt.
    let plan = svc.get_note_by_path(&a, "Import/Plan.md").unwrap();
    svc.update_note(
        &a,
        plan.id,
        NotePatch {
            body_md: Some("lokal geändert".into()),
            ..NotePatch::default()
        },
    )
    .unwrap();
    let v2 = zip_of(&[
        (
            "Vault/Idee.md",
            "---\ntags: [rust]\n---\nSiehe [[Plan]] neu",
        ),
        ("Vault/Plan.md", "Plan v2"),
    ]);
    let r = run(&svc, &a, &v2, "Import");
    assert_eq!((r.update, r.local_edit), (1, 1));
    assert!(
        svc.get_note_by_path(&a, "Import/Idee.md")
            .unwrap()
            .body_md
            .ends_with("neu")
    );
    assert_eq!(
        svc.get_note_by_path(&a, "Import/Plan.md").unwrap().body_md,
        "lokal geändert"
    );

    // Lokal gelöscht bleibt gelöscht.
    svc.delete_note(&a, idee.id, None).unwrap();
    let r = run(&svc, &a, &v2, "Import");
    assert_eq!(r.local_delete, 1);
    assert!(svc.get_note_by_path(&a, "Import/Idee.md").is_err());
}

#[test]
fn import_adopts_identical_existing_note_and_avoids_path_clash() {
    let (svc, a) = setup();
    let zip = zip_of(&[("A.md", "gleich"), ("B.md", "import")]);
    svc.create_note(
        &a,
        blossom_service::domain::NewNote {
            path: Some("A.md".into()),
            title: "A".into(),
            body_md: "gleich".into(),
            ..Default::default()
        },
    )
    .unwrap();
    svc.create_note(
        &a,
        blossom_service::domain::NewNote {
            path: Some("B.md".into()),
            title: "B".into(),
            body_md: "andere Notiz".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let r = run(&svc, &a, &zip, "");
    assert_eq!((r.unchanged, r.create), (1, 1));
    assert_eq!(svc.list_notes(&a, &NoteQuery::default()).unwrap().len(), 3);
    assert!(svc.get_note_by_path(&a, "B (2).md").is_ok());
    // Wiederholung: alles bekannt.
    let r = run(&svc, &a, &zip, "");
    assert_eq!((r.unchanged, r.create), (2, 0));
}

#[test]
fn invalid_zip_is_a_validation_error() {
    assert!(open_vault(b"nope").is_err());
}

/// Quelle wie ein anderer Blossom-Server: Text erst auf Anfrage, mit Wissen und Entitäten.
struct Fake {
    version: std::sync::atomic::AtomicU32,
}

impl Fake {
    fn hash(&self) -> String {
        format!(
            "v{}",
            self.version.load(std::sync::atomic::Ordering::Relaxed)
        )
    }
}

impl blossom_service::ImportSource for Fake {
    fn kind(&self) -> String {
        "blossom:test".into()
    }
    fn notes(&self) -> Result<Vec<SourceNote>, SourceError> {
        Ok(vec![SourceNote {
            key: "n1".into(),
            path: "Pi/Setup.md".into(),
            title: "Setup".into(),
            tags: vec!["pi".into()],
            hash: self.hash(),
            body: None,
            preferred_id: None,
            entities: vec![EntityRef {
                name: "Pi 5".into(),
                entity_type: Some("device".into()),
            }],
        }])
    }
    fn load_body(&self, _: &SourceNote) -> Result<String, SourceError> {
        Ok(format!("Text {}", self.hash()))
    }
    fn knowledge(&self) -> Result<Vec<SourceKnowledge>, SourceError> {
        Ok(vec![SourceKnowledge {
            key: "k1".into(),
            hash: self.hash(),
            content: format!("Der Pi läuft 24/7 ({})", self.hash()),
            kind: KnowledgeKind::Fact,
            scope: None,
            confidence: None,
            source_ref: None,
            valid_from: None,
            valid_to: None,
            preferred_id: None,
            entities: vec![EntityRef {
                name: "Pi 5".into(),
                entity_type: Some("device".into()),
            }],
        }])
    }
}

#[test]
fn imports_notes_knowledge_and_entities_from_a_remote_style_source() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    let a = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![
            Scope::NotesRead,
            Scope::NotesWrite,
            Scope::KnowledgeRead,
            Scope::KnowledgeWrite,
        ],
        rights: Default::default(),
    };
    let src = Fake {
        version: std::sync::atomic::AtomicU32::new(1),
    };
    let opts = ImportOptions {
        folder: "Import/test".into(),
    };
    let go = |src: &Fake| {
        let job = svc.create_import_job(&a, "blossom:test").unwrap();
        svc.run_import_job(&a, job.id, src, &opts);
        svc.get_import_job(&a, job.id).unwrap().report.unwrap()
    };

    let preview = svc.preview_import(&a, &src, &opts).unwrap();
    assert_eq!(
        (preview.total, preview.knowledge, preview.create),
        (2, 1, 2)
    );

    let r = go(&src);
    assert_eq!((r.create, r.failed), (2, 0), "{:?}", r.errors);
    let note = svc.get_note_by_path(&a, "Import/test/Pi/Setup.md").unwrap();
    assert_eq!(note.body_md, "Text v1");
    assert_eq!(
        svc.list_knowledge(&a, &Default::default()).unwrap().len(),
        1
    );

    assert_eq!(go(&src).unchanged, 2);

    src.version.store(2, std::sync::atomic::Ordering::Relaxed);
    let r = go(&src);
    assert_eq!((r.update, r.unchanged), (2, 0));
    assert_eq!(
        svc.get_note_by_path(&a, "Import/test/Pi/Setup.md")
            .unwrap()
            .body_md,
        "Text v2"
    );
    let k = svc.list_knowledge(&a, &Default::default()).unwrap();
    assert_eq!(k.len(), 1);
    assert!(k[0].content.contains("v2"));
}

#[test]
fn backup_snapshot_restores_into_a_fresh_instance_with_original_ids() {
    use blossom_service::domain::{EntityRef, NewKnowledge, NewNote};
    let (src, sa) = {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let owner = svc.ensure_owner("jakob@example.com").unwrap();
        let a = Actor {
            owner_id: owner,
            client_id: None,
            source: Source::Web,
            scopes: vec![
                Scope::NotesRead,
                Scope::NotesWrite,
                Scope::KnowledgeRead,
                Scope::KnowledgeWrite,
            ],
            rights: Default::default(),
        };
        (svc, a)
    };
    let note = src
        .create_note(
            &sa,
            NewNote {
                path: Some("Pi/Setup.md".into()),
                title: "Setup".into(),
                body_md: "Text".into(),
                tags: vec!["pi".into()],
                entities: vec![EntityRef {
                    name: "Pi 5".into(),
                    entity_type: Some("device".into()),
                }],
                ..NewNote::default()
            },
        )
        .unwrap();
    src.add_knowledge(
        &sa,
        NewKnowledge {
            content: "Der Pi läuft 24/7".into(),
            entities: vec![EntityRef {
                name: "Pi 5".into(),
                entity_type: Some("device".into()),
            }],
            ..NewKnowledge::default()
        },
    )
    .unwrap();

    let dir = std::env::temp_dir().join(format!("blossom-backup-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("snap.db");
    let _ = std::fs::remove_file(&file);
    src.snapshot(&file).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    // Frische Instanz: Wiederherstellen mit ursprünglicher ID.
    let (dst, da) = setup();
    let da = Actor {
        scopes: vec![
            Scope::NotesRead,
            Scope::NotesWrite,
            Scope::KnowledgeRead,
            Scope::KnowledgeWrite,
        ],
        ..da
    };
    let opts = ImportOptions::default();
    let source = open_snapshot(&bytes).unwrap();
    let preview = dst.preview_import(&da, source.as_ref(), &opts).unwrap();
    assert_eq!((preview.total, preview.create), (2, 2));
    let job = dst.create_import_job(&da, "backup").unwrap();
    dst.run_import_job(&da, job.id, source.as_ref(), &opts);
    let r = dst.get_import_job(&da, job.id).unwrap().report.unwrap();
    assert_eq!((r.create, r.failed), (2, 0), "{:?}", r.errors);
    let restored = dst.get_note_by_path(&da, "Pi/Setup.md").unwrap();
    assert_eq!(restored.id, note.id);
    assert_eq!(restored.tags, ["pi"]);

    // Noch einmal derselbe Snapshot: nichts passiert. Eigene Instanz: übernimmt ohne Duplikat.
    let source = open_snapshot(&bytes).unwrap();
    let again = dst.preview_import(&da, source.as_ref(), &opts).unwrap();
    assert_eq!((again.unchanged, again.create), (2, 0));
    let own = open_snapshot(&bytes).unwrap();
    let own_preview = src.preview_import(&sa, own.as_ref(), &opts).unwrap();
    assert_eq!((own_preview.unchanged, own_preview.create), (2, 0));

    assert!(open_snapshot(b"definitely not sqlite").is_err());
}
