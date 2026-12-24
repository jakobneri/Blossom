-- Business B5 (ADR 0030): verknüpfte Konten. Wer sein Privates auf einer eigenen Instanz hält,
-- bekommt auf der Team-Instanz keinen persönlichen Workspace, nur Mitgliedschaften.
-- Nur hinzufügend: Markierungen in eigenen Tabellen statt neuer Spalten.
CREATE TABLE IF NOT EXISTS linked_user (
    user_id     BLOB PRIMARY KEY REFERENCES user (id),
    created_at  INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Einladungen, die ein verknüpftes Konto anlegen (statt eines Kontos mit eigenem Bereich).
CREATE TABLE IF NOT EXISTS invite_linked (
    invite_id   BLOB PRIMARY KEY REFERENCES invite (id)
) STRICT, WITHOUT ROWID;
