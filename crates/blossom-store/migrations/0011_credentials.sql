-- Lokale Anmeldedaten (Business-Spec B1, Browser-Setup): Passwort-Hash je Nutzer.
CREATE TABLE IF NOT EXISTS credential (
    user_id     BLOB NOT NULL REFERENCES user (id),
    kind        TEXT NOT NULL CHECK (kind IN ('password')),
    hash        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (user_id, kind)
) STRICT;

-- Instanzweite Einstellungen (z. B. gewählte Login-Methoden aus dem Setup). Keine Secrets.
CREATE TABLE IF NOT EXISTS instance_setting (
    key    TEXT PRIMARY KEY,
    value  TEXT NOT NULL
) STRICT;
