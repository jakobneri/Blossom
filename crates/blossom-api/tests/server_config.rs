use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{
    ClientKind, Error, SERVER_CONFIG_SPECS, ServerConfigBackend, Service, Store, domain::Scope,
};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Fake {
    values: Mutex<BTreeMap<&'static str, f64>>,
    over: Mutex<std::collections::BTreeSet<&'static str>>,
    read_only: bool,
}

impl ServerConfigBackend for Fake {
    fn current(&self) -> BTreeMap<&'static str, f64> {
        self.values.lock().unwrap().clone()
    }
    fn base(&self) -> BTreeMap<&'static str, f64> {
        SERVER_CONFIG_SPECS
            .iter()
            .map(|s| (s.key, s.default))
            .collect()
    }
    fn overridden(&self) -> std::collections::BTreeSet<&'static str> {
        self.over.lock().unwrap().clone()
    }
    fn apply(&self, changes: &BTreeMap<&'static str, Option<f64>>) -> blossom_service::Result<()> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        let mut v = self.values.lock().unwrap();
        for (k, c) in changes {
            let spec = SERVER_CONFIG_SPECS.iter().find(|s| s.key == *k).unwrap();
            v.insert(k, c.unwrap_or(spec.default));
            if c.is_some() {
                self.over.lock().unwrap().insert(k);
            } else {
                self.over.lock().unwrap().remove(k);
            }
        }
        Ok(())
    }
}

struct App {
    router: Router,
    admin: String,
    agent_admin: String,
    web_reader: String,
}

fn app(read_only: bool, with_backend: bool) -> App {
    let mut svc = Service::new(Store::open_in_memory().unwrap());
    if with_backend {
        let values = SERVER_CONFIG_SPECS
            .iter()
            .map(|s| (s.key, s.default))
            .collect();
        svc = svc.with_server_config(Arc::new(Fake {
            values: Mutex::new(values),
            over: Mutex::default(),
            read_only,
        }));
    }
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    let token = |name: &str, kind, scopes: &[Scope]| {
        svc.create_api_token(owner, name, kind, scopes).unwrap().1
    };
    let admin = token("admin", ClientKind::Web, &[Scope::Admin]);
    let agent_admin = token("agent", ClientKind::Agent, &[Scope::Admin]);
    let web_reader = token("reader", ClientKind::Web, &[Scope::NotesRead]);
    App {
        router: blossom_api::router(Arc::new(svc)),
        admin,
        agent_admin,
        web_reader,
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
            .uri(uri)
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
}

fn value_of(v: &Value, key: &str) -> f64 {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == key)
        .unwrap()["value"]
        .as_f64()
        .unwrap()
}

#[tokio::test]
async fn only_the_user_admin_may_read_and_write() {
    let a = app(false, true);
    let (st, body) = a
        .call(Method::GET, "/api/v1/server-config", &a.admin, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 6);
    assert_eq!(value_of(&body, "limits.requests_per_minute"), 600.0);
    // Ein Agent ist nie Nutzer, auch nicht mit Scope admin.
    for method in [Method::GET, Method::PATCH] {
        let (st, body) = a
            .call(
                method,
                "/api/v1/server-config",
                &a.agent_admin,
                Some(json!({"set": {}})),
            )
            .await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{body}");
    }
    // Nutzer ohne admin ebenso.
    let (st, _) = a
        .call(Method::GET, "/api/v1/server-config", &a.web_reader, None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = a
        .call(Method::GET, "/api/v1/server-config", "bogus", None)
        .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn patch_sets_resets_and_audits() {
    let a = app(false, true);
    let (st, body) = a
        .call(
            Method::PATCH,
            "/api/v1/server-config",
            &a.admin,
            Some(json!({"set": {"limits.requests_per_minute": 900.0, "embed.similar_threshold": 0.6}})),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(value_of(&body, "limits.requests_per_minute"), 900.0);
    assert_eq!(value_of(&body, "embed.similar_threshold"), 0.6);
    let flag = |b: &Value, key: &str| {
        b["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == key)
            .unwrap()["overridden"]
            .as_bool()
            .unwrap()
    };
    assert!(flag(&body, "limits.requests_per_minute"));
    assert!(!flag(&body, "limits.auth_requests_per_minute"));
    let (st, body) = a
        .call(
            Method::PATCH,
            "/api/v1/server-config",
            &a.admin,
            Some(json!({"reset": ["limits.requests_per_minute"]})),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(value_of(&body, "limits.requests_per_minute"), 600.0);
    assert_eq!(value_of(&body, "embed.similar_threshold"), 0.6);
    let (_, audit) = a.call(Method::GET, "/api/v1/audit", &a.admin, None).await;
    let n = audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "server_config.update")
        .count();
    assert_eq!(n, 2, "{audit}");
}

#[tokio::test]
async fn invalid_requests_are_422_and_change_nothing() {
    let a = app(false, true);
    for body in [
        json!({"set": {"storage.data_dir": 1}}),
        json!({"set": {"limits.auth_requests_per_minute": 0}}),
        json!({"set": {"embed.unload_after_idle_secs": 0}}),
        json!({"set": {"embed.similar_threshold": 0.99}}),
        json!({"set": {"limits.requests_per_minute": 10.5}}),
        json!({"reset": ["auth.secrets_file"]}),
        json!({"set": {"nope": 1}, "extra": true}),
    ] {
        let (st, err) = a
            .call(
                Method::PATCH,
                "/api/v1/server-config",
                &a.admin,
                Some(body.clone()),
            )
            .await;
        assert!(
            st == StatusCode::UNPROCESSABLE_ENTITY,
            "{body} -> {st} {err}"
        );
    }
    let (_, body) = a
        .call(Method::GET, "/api/v1/server-config", &a.admin, None)
        .await;
    assert_eq!(value_of(&body, "limits.auth_requests_per_minute"), 30.0);
    assert_eq!(value_of(&body, "embed.similar_threshold"), 0.75);
    // Alle Probleme auf einmal.
    let (_, err) = a
        .call(
            Method::PATCH,
            "/api/v1/server-config",
            &a.admin,
            Some(json!({"set": {"limits.auth_requests_per_minute": 0, "embed.unload_after_idle_secs": 0}})),
        )
        .await;
    assert_eq!(err["error"], "invalid");
    assert_eq!(
        err["message"]
            .as_str()
            .unwrap()
            .matches("must be between")
            .count(),
        2
    );
}

#[tokio::test]
async fn read_only_file_is_409_and_missing_backend_is_404() {
    let a = app(true, true);
    let (st, err) = a
        .call(
            Method::PATCH,
            "/api/v1/server-config",
            &a.admin,
            Some(json!({"set": {"limits.requests_per_minute": 700}})),
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(err["error"], "read_only");
    let b = app(false, false);
    let (st, _) = b
        .call(Method::GET, "/api/v1/server-config", &b.admin, None)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}
