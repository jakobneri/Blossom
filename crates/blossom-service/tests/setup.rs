use blossom_service::{Error, LoginMethod, Service, SetupRequest, Store};

fn req(token: &str, password: &str) -> SetupRequest {
    SetupRequest {
        token: token.into(),
        methods: vec![LoginMethod::Local],
        email: "Admin@Example.com".into(),
        password: password.into(),
    }
}

fn fresh() -> Service {
    Service::new(Store::open_in_memory().unwrap())
}

#[test]
fn setup_creates_admin_once_and_password_login_works() {
    let svc = fresh();
    assert!(svc.setup_status().unwrap().setup_required);
    let token = svc.begin_setup().unwrap().expect("token on fresh instance");

    // falscher Token, schwaches Passwort, leere Methoden
    assert!(matches!(
        svc.complete_setup(&req("nope", "long-enough-pw")),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        svc.complete_setup(&req(&token, "short")),
        Err(Error::Validation(_))
    ));
    let mut none = req(&token, "long-enough-pw");
    none.methods.clear();
    assert!(matches!(
        svc.complete_setup(&none),
        Err(Error::Validation(_))
    ));
    assert!(svc.setup_status().unwrap().setup_required);

    let (session, info) = svc.complete_setup(&req(&token, "long-enough-pw")).unwrap();
    assert_eq!(info.email, "admin@example.com");
    assert_eq!(info.role, "admin");
    assert!(svc.authenticate_session(&session.token).is_ok());
    assert_eq!(svc.login_methods().unwrap(), vec!["local"]);
    let st = svc.setup_status().unwrap();
    assert!(!st.setup_required && st.local_login);

    // Token ist verbraucht, Setup bleibt zu.
    assert!(matches!(
        svc.complete_setup(&req(&token, "long-enough-pw")),
        Err(Error::Unauthorized)
    ));
    assert!(svc.begin_setup().unwrap().is_none());

    assert!(
        svc.login_password("ADMIN@example.com", "long-enough-pw")
            .is_ok()
    );
    assert!(matches!(
        svc.login_password("admin@example.com", "wrong-password"),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        svc.login_password("who@example.com", "long-enough-pw"),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn existing_installation_needs_no_setup() {
    let svc = fresh();
    svc.ensure_owner("jakob@example.com").unwrap();
    assert!(svc.begin_setup().unwrap().is_none());
    assert!(!svc.setup_status().unwrap().setup_required);
    // Google-Konto ohne Passwort kann sich nicht lokal anmelden.
    assert!(matches!(
        svc.login_password("jakob@example.com", "anything-long"),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        svc.complete_setup(&req("x", "long-enough-pw")),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn google_can_be_chosen_next_to_local_and_token_stays_checkable() {
    let svc = fresh();
    let token = svc.begin_setup().unwrap().unwrap();
    assert!(svc.check_setup_token("nope").is_err());
    assert!(svc.check_setup_token(&token).is_ok());
    let mut r = req(&token, "long-enough-pw");
    r.methods = vec![LoginMethod::Local, LoginMethod::Google];
    svc.complete_setup(&r).unwrap();
    assert_eq!(svc.login_methods().unwrap(), vec!["local", "google"]);
    assert!(svc.check_setup_token(&token).is_err());
}
