-- Business B5 (ADR 0030): Verbindung zu einer fremden Blossom-Instanz (Modell B). Der Token
-- steht nur verschlüsselt hier (AEAD, Schlüssel in einer eigenen Datei mit Rechten 0600).
-- Nur hinzufügend.
CREATE TABLE IF NOT EXISTS remote_instance (
    id          BLOB PRIMARY KEY,
    user_id     BLOB NOT NULL REFERENCES user (id),
    name        TEXT NOT NULL,
    base_url    TEXT NOT NULL,
    token_enc   BLOB NOT NULL,
    created_at  INTEGER NOT NULL,
    last_ok_at  INTEGER,
    UNIQUE (user_id, base_url)
) STRICT, WITHOUT ROWID;
