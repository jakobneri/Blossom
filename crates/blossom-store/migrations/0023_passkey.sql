-- Passkeys (WebAuthn, ES256) als zusätzliche Anmeldung. Nur hinzufügend.
-- Gespeichert wird nur der öffentliche Schlüssel (SEC1, 65 Byte).
CREATE TABLE IF NOT EXISTS passkey (
    id             BLOB PRIMARY KEY,
    user_id        BLOB NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    credential_id  BLOB NOT NULL UNIQUE,
    public_key     BLOB NOT NULL,
    sign_count     INTEGER NOT NULL DEFAULT 0,
    name           TEXT NOT NULL,
    created_at     INTEGER NOT NULL,
    last_used      INTEGER
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS passkey_user ON passkey (user_id);
