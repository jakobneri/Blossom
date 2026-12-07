-- Web-Sessions nach Google-Login (Spec §11): Cookie-Token nur als Hash, CSRF-Token pro Session.
CREATE TABLE web_session (
    token_hash  BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    csrf        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL,
    last_seen   INTEGER
) STRICT;
CREATE INDEX web_session_owner ON web_session (owner_id);
