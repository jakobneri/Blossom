use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{ClientKind, Service, Store, domain::Scope};
use serde_json::{Value, json};
use tower::ServiceExt;

struct App {
    svc: Arc<Service>,
    router: Router,
    owner: blossom_service::domain::Id,
    user: String,
    agent: String,
    agent_id: String,
}

const ALL: [Scope; 5] = [
    Scope::NotesRead,
    Scope::NotesWrite,
    Scope::KnowledgeRead,
    Scope::KnowledgeWrite,
    Scope::Admin,
];

fn app() -> App {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    svc.use_start_fields(owner).unwrap();
    let user = svc
        .create_api_token(owner, "web", ClientKind::Web, &ALL)
        .unwrap()
        .1;
    let (client, agent) = svc
        .create_api_token(owner, "Helper", ClientKind::Agent, &ALL)
        .unwrap();
    App {
        router: blossom_api::router(svc.clone()),
        svc,
        owner,
        user,
        agent,
        agent_id: client.id.to_string(),
    }
}

impl App {
    async fn call(
        &self,
        method: Method,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{uri}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn note(&self, title: &str) -> Value {
        let (st, n) = self
            .call(
                Method::POST,
                "/notes",
                &self.user,
                Some(json!({ "title": title, "body_md": "text" })),
            )
            .await;
        assert_eq!(st, StatusCode::CREATED, "{n}");
        n
    }

    async fn rights(&self, body: Value) -> Value {
        let (st, r) = self
            .call(
                Method::PUT,
                &format!("/clients/{}/rights", self.agent_id),
                &self.user,
                Some(body),
            )
            .await;
        assert_eq!(st, StatusCode::OK, "{r}");
        r
    }
}

#[tokio::test]
async fn agents_start_open_and_users_manage_rights() {
    let a = app();
    let path = format!("/clients/{}/rights", a.agent_id);
    let (st, r) = a.call(Method::GET, &path, &a.user, None).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["version"], 0);
    assert_eq!(
        (r["read"].clone(), r["delete"].clone()),
        (json!(true), json!(true))
    );
    let r = a.rights(json!({ "delete": false, "version": 0 })).await;
    assert_eq!(r["version"], 1);
    assert_eq!(r["delete"], false);
    assert_eq!(r["save"], true, "missing keys mean the default");
    // Veraltete Version: 409.
    let (st, _) = a
        .call(Method::PUT, &path, &a.user, Some(json!({ "version": 0 })))
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    // Unbekannter Schlüssel: 422.
    let (st, _) = a
        .call(Method::PUT, &path, &a.user, Some(json!({ "admin": true })))
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // Ein Workspace, der keine ID ist: 422.
    let (st, _) = a
        .call(
            Method::PUT,
            &path,
            &a.user,
            Some(json!({ "fields": { "x": ["a"] } })),
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn agents_cannot_read_or_change_rights_not_even_their_own() {
    let a = app();
    let path = format!("/clients/{}/rights", a.agent_id);
    for (m, p, b) in [
        (Method::GET, path.as_str(), None),
        (Method::PUT, path.as_str(), Some(json!({ "delete": true }))),
        (Method::GET, "/clients/default/rights", None),
        (Method::PUT, "/clients/default/rights", Some(json!({}))),
        (Method::POST, "/entries/lock", Some(json!({ "items": [] }))),
    ] {
        let (st, body) = a.call(m, p, &a.agent, b).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{p}: {body}");
    }
    a.rights(json!({ "delete": false })).await;
    let (st, me) = a
        .call(Method::GET, "/clients/me/rights", &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(me["delete"], false);
    assert_eq!(me["name"], "Helper");
    let (_, me) = a
        .call(Method::GET, "/clients/me/rights", &a.user, None)
        .await;
    assert_eq!(me["delete"], true);
}

#[tokio::test]
async fn missing_rights_block_rest_and_service_paths() {
    let a = app();
    let n = a.note("Eins").await;
    let id = n["id"].as_str().unwrap();
    a.rights(json!({ "delete": false })).await;
    let (st, body) = a
        .call(Method::DELETE, &format!("/notes/{id}"), &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "right_missing");
    assert_eq!(body["right"], "delete");
    // Bearbeiten bleibt erlaubt.
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/notes/{id}"),
            &a.agent,
            Some(json!({ "body_md": "neu" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);

    a.rights(json!({ "save": false, "delete": false, "version": 1 }))
        .await;
    let (st, body) = a
        .call(
            Method::POST,
            "/notes",
            &a.agent,
            Some(json!({ "title": "Neu" })),
        )
        .await;
    assert_eq!(
        (st, body["right"].clone()),
        (StatusCode::FORBIDDEN, json!("save"))
    );

    a.rights(json!({ "read": false, "version": 2 })).await;
    for uri in ["/notes", "/search?q=text", "/graph", "/folders/list"] {
        let (st, body) = a.call(Method::GET, uri, &a.agent, None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri}: {body}");
        assert_eq!(body["error"], "right_missing", "{uri}");
    }
    // Der Nutzer ist davon nie betroffen.
    let (st, _) = a.call(Method::GET, "/notes", &a.user, None).await;
    assert_eq!(st, StatusCode::OK);
    // Direkt über den Service (so rufen MCP-Tools): gleiches Ergebnis.
    let actor = a.svc.authenticate(&a.agent).unwrap();
    assert!(matches!(
        a.svc
            .get_note(&actor, n["id"].as_str().unwrap().parse().unwrap()),
        Err(blossom_service::Error::RightMissing("read"))
    ));
}

#[tokio::test]
async fn settings_right_is_separate_from_read_and_save() {
    let a = app();
    let (st, _) = a.call(Method::GET, "/settings", &a.agent, None).await;
    assert_eq!(st, StatusCode::OK);
    a.rights(json!({ "settings": false })).await;
    for (m, b) in [
        (Method::GET, None),
        (
            Method::PATCH,
            Some(json!({ "set": { "graph.physics.gravity": 0.5 } })),
        ),
    ] {
        let (st, body) = a.call(m, "/settings", &a.agent, b).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["right"], "settings");
    }
    // Nur `settings`: lesen und speichern von Einträgen zu, Einstellungen trotzdem offen.
    a.rights(json!({ "read": false, "save": false, "version": 1 }))
        .await;
    let (st, body) = a
        .call(
            Method::PATCH,
            "/settings",
            &a.agent,
            Some(json!({ "set": { "graph.physics.gravity": 0.5 } })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn default_template_applies_to_new_agents_only() {
    let a = app();
    let (st, d) = a
        .call(Method::GET, "/clients/default/rights", &a.user, None)
        .await;
    assert_eq!(
        (st, d["version"].clone(), d["delete"].clone()),
        (StatusCode::OK, json!(0), json!(true))
    );
    let (st, d) = a
        .call(
            Method::PUT,
            "/clients/default/rights",
            &a.user,
            Some(json!({ "delete": false })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{d}");
    assert_eq!(d["version"], 1);
    let (_, vorher) = a
        .call(
            Method::GET,
            &format!("/clients/{}/rights", a.agent_id),
            &a.user,
            None,
        )
        .await;
    assert_eq!(vorher["delete"], true, "existing clients are not changed");
    let (client, token) = a
        .svc
        .create_api_token(a.owner, "Neu", ClientKind::Agent, &ALL)
        .unwrap();
    let (_, neu) = a
        .call(Method::GET, "/clients/me/rights", &token, None)
        .await;
    assert_eq!(neu["delete"], false);
    assert_eq!(neu["client_id"], client.id.to_string());
    // Ein neuer Web-Client bekommt keine Beschränkung.
    let (_, web) = a
        .svc
        .create_api_token(a.owner, "w2", ClientKind::Web, &ALL)
        .unwrap();
    let (_, me) = a.call(Method::GET, "/clients/me/rights", &web, None).await;
    assert_eq!(me["delete"], true);
}

#[tokio::test]
async fn locked_entries_are_taboo_for_agents_only() {
    let a = app();
    let n = a.note("Wichtig").await;
    let id = n["id"].as_str().unwrap().to_owned();
    let v = n["version"].as_i64().unwrap();
    // Agenten können nicht sperren.
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/entries/note/{id}/lock"),
            &a.agent,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, l) = a
        .call(
            Method::POST,
            &format!("/entries/note/{id}/lock"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{l}");
    assert_eq!(
        (l["locked"].clone(), l["version"].clone()),
        (json!(true), json!(v + 1))
    );
    // Schon gesperrt: unverändert, keine neue Version.
    let (_, l2) = a
        .call(
            Method::POST,
            &format!("/entries/note/{id}/lock"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(l2["version"], v + 1);

    for (m, uri, body) in [
        (
            Method::PATCH,
            format!("/notes/{id}"),
            Some(json!({ "body_md": "x" })),
        ),
        (Method::DELETE, format!("/notes/{id}"), None),
        (
            Method::POST,
            format!("/notes/{id}/rename"),
            Some(json!({ "title": "Anders" })),
        ),
    ] {
        let (st, body) = a.call(m, &uri, &a.agent, body).await;
        assert_eq!(st, StatusCode::LOCKED, "{uri}: {body}");
        assert_eq!(body["error"], "locked");
        assert_eq!(body["message"], "locked by the user, ask before changing");
        assert_eq!(body["entries"], json!([{ "kind": "note", "id": id }]));
    }
    // Wiederherstellen einer alten Fassung ist auch eine Änderung.
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/notes/{id}/revisions/{v}/restore"),
            &a.agent,
            Some(json!({})),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED);
    // Der Nutzer ist nie gesperrt.
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/notes/{id}"),
            &a.user,
            Some(json!({ "body_md": "vom Nutzer" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    // Entsperren: danach darf der Agent wieder.
    let (st, u) = a
        .call(
            Method::POST,
            &format!("/entries/note/{id}/unlock"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{u}");
    assert_eq!(u["locked"], false);
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/notes/{id}"),
            &a.agent,
            Some(json!({ "body_md": "vom Agenten" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn order_is_right_then_lock_and_folder_ops_are_all_or_nothing() {
    let a = app();
    let (st, n1) = a
        .call(
            Method::POST,
            "/notes",
            &a.user,
            Some(json!({ "title": "A", "path": "Alt/a.md" })),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{n1}");
    let (_, n2) = a
        .call(
            Method::POST,
            "/notes",
            &a.user,
            Some(json!({ "title": "B", "path": "Alt/b.md" })),
        )
        .await;
    let (id1, id2) = (n1["id"].as_str().unwrap(), n2["id"].as_str().unwrap());
    let (st, _) = a
        .call(
            Method::POST,
            "/entries/lock",
            &a.user,
            Some(json!({ "items": [{ "kind": "note", "id": id2 }] })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let (st, body) = a
        .call(
            Method::POST,
            "/folders/move",
            &a.agent,
            Some(json!({ "from": "Alt", "to": "Neu" })),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED, "{body}");
    assert_eq!(body["entries"], json!([{ "kind": "note", "id": id2 }]));
    let (_, n) = a
        .call(Method::GET, &format!("/notes/{id1}"), &a.user, None)
        .await;
    assert_eq!(n["path"], "Alt/a.md", "nothing moved");
    let (st, _) = a
        .call(
            Method::POST,
            "/notes/move",
            &a.agent,
            Some(json!({ "ids": [id1, id2], "folder": "Neu" })),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED);
    let (_, n) = a
        .call(Method::GET, &format!("/notes/{id1}"), &a.user, None)
        .await;
    assert_eq!(n["path"], "Alt/a.md");
    // Fehlt das Recht, gewinnt 403 vor 423.
    a.rights(json!({ "save": false })).await;
    let (st, body) = a
        .call(
            Method::PATCH,
            &format!("/notes/{id2}"),
            &a.agent,
            Some(json!({ "body_md": "x" })),
        )
        .await;
    assert_eq!(
        (st, body["error"].clone()),
        (StatusCode::FORBIDDEN, json!("right_missing"))
    );
    // Sammel-Sperre: höchstens 200, mindestens 1.
    let (st, _) = a
        .call(
            Method::POST,
            "/entries/lock",
            &a.user,
            Some(json!({ "items": [] })),
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // Unbekannter Eintrag: 404, nichts gesperrt (alle oder keiner).
    let (st, _) = a
        .call(
            Method::POST,
            "/entries/unlock",
            &a.user,
            Some(json!({ "items": [
                { "kind": "note", "id": id2 },
                { "kind": "note", "id": "019b4c00-0000-7000-8000-0000000000ff" }
            ] })),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/notes/{id2}"),
            &a.user,
            Some(json!({ "body_md": "u" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn superseding_a_locked_knowledge_entry_is_locked() {
    let a = app();
    let (st, k) = a
        .call(
            Method::POST,
            "/knowledge",
            &a.user,
            Some(json!({ "content": "Alter Fakt über Wasser", "kind": "fact" })),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{k}");
    let id = k["knowledge"]["id"]
        .as_str()
        .or(k["id"].as_str())
        .unwrap()
        .to_owned();
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/entries/knowledge/{id}/lock"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let (st, body) = a
        .call(
            Method::POST,
            "/knowledge",
            &a.agent,
            Some(json!({ "content": "Neuer Fakt über Feuer", "kind": "fact", "supersedes": id })),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED, "{body}");
}

/// Nutzer legt je eine Notiz in zwei Feldern und eine ohne Feld an; der Agent sieht nur `privat`.
async fn field_setup(a: &App, unassigned: bool) -> (String, String, String) {
    let mut ids = Vec::new();
    for (title, path) in [
        ("Privatnotiz geheim", "Privat/a.md"),
        ("Gamingnotiz geheim", "Gaming/b.md"),
        ("Loseblatt geheim", "Inbox/c.md"),
    ] {
        let (st, n) = a
            .call(
                Method::POST,
                "/notes",
                &a.user,
                Some(json!({ "title": title, "path": path, "body_md": "geheim" })),
            )
            .await;
        assert_eq!(st, StatusCode::CREATED, "{n}");
        ids.push(n["id"].as_str().unwrap().to_owned());
    }
    // Erster Aufruf leitet die Zuordnung aus den Ordnern ab.
    let (st, f) = a.call(Method::GET, "/fields", &a.user, None).await;
    assert_eq!(st, StatusCode::OK, "{f}");
    let ws = a.owner.to_string();
    a.rights(json!({ "fields": { ws: ["privat"] }, "unassigned": unassigned }))
        .await;
    (ids[0].clone(), ids[1].clone(), ids[2].clone())
}

#[tokio::test]
async fn agents_only_see_their_fields_and_hidden_ones_are_404() {
    let a = app();
    let (privat, gaming, inbox) = field_setup(&a, false).await;
    // GET /fields: nur sichtbare Felder, keine nicht zugeordneten.
    let (_, f) = a.call(Method::GET, "/fields", &a.agent, None).await;
    let ids: Vec<&str> = f["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["privat"], "{f}");
    assert_eq!(f["unassigned"]["entries"], 0);
    let (_, fu) = a.call(Method::GET, "/fields", &a.user, None).await;
    assert!(fu["fields"].as_array().unwrap().len() > 1);
    // Einträge, Notizen, Suche, Ordner.
    let (_, e) = a.call(Method::GET, "/entries", &a.agent, None).await;
    assert_eq!(e["total"], 1, "{e}");
    let (_, l) = a.call(Method::GET, "/notes", &a.agent, None).await;
    assert_eq!(l.as_array().unwrap().len(), 1, "{l}");
    let (_, s) = a
        .call(Method::GET, "/search?q=geheim", &a.agent, None)
        .await;
    assert!(
        s.as_array().unwrap().iter().all(|h| h["id"] == privat),
        "{s}"
    );
    let (_, tree) = a.call(Method::GET, "/folders", &a.agent, None).await;
    let text = tree.to_string();
    assert!(
        text.contains("Privat") && !text.contains("Gaming") && !text.contains("Inbox"),
        "{text}"
    );
    for hidden in [&gaming, &inbox] {
        let (st, _) = a
            .call(Method::GET, &format!("/notes/{hidden}"), &a.agent, None)
            .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        let (st, _) = a
            .call(
                Method::PATCH,
                &format!("/notes/{hidden}"),
                &a.agent,
                Some(json!({ "body_md": "x" })),
            )
            .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "404, not 403 or 423");
        let (st, _) = a
            .call(Method::DELETE, &format!("/notes/{hidden}"), &a.agent, None)
            .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
    }
    let (st, _) = a
        .call(Method::GET, &format!("/notes/{privat}"), &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    // Ziel in unsichtbarem Feld: 404.
    let (st, body) = a
        .call(
            Method::POST,
            "/entries/assign",
            &a.agent,
            Some(json!({ "items": [{ "kind": "note", "id": privat }], "target": { "field": "gaming" } })),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND, "{body}");
    let (st, _) = a
        .call(
            Method::POST,
            "/topics",
            &a.agent,
            Some(json!({ "field": "gaming", "name": "Neu" })),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Einstellungen: nur sichtbare Felder.
    let (_, set) = a.call(Method::GET, "/settings", &a.agent, None).await;
    assert!(!set["toml"].to_string().contains("gaming"), "{set}");
    // Der Nutzer sieht weiter alles.
    let (_, all) = a.call(Method::GET, "/notes", &a.user, None).await;
    assert_eq!(all.as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn unassigned_entries_follow_the_unassigned_right() {
    let a = app();
    let (_, _, inbox) = field_setup(&a, true).await;
    let (st, _) = a
        .call(Method::GET, &format!("/notes/{inbox}"), &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    let (_, e) = a.call(Method::GET, "/entries", &a.agent, None).await;
    assert_eq!(e["total"], 2, "{e}");
}

#[tokio::test]
async fn agent_can_save_unassigned_entry_even_without_the_unassigned_right() {
    let a = app();
    field_setup(&a, false).await;
    let (st, body) = a
        .call(
            Method::POST,
            "/entries",
            &a.agent,
            Some(json!({ "text": "Neue Idee ohne Ziel" })),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(body["title"], "Neue Idee ohne Ziel");
}
