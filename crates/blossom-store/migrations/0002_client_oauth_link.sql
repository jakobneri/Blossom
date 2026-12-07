-- Verbindet einen verbundenen Client (client, für Audit/Revision) mit seiner
-- OAuth-Registrierung (oauth_client). Pro Nutzer und OAuth-Client genau ein Eintrag.
ALTER TABLE client ADD COLUMN oauth_client_id TEXT REFERENCES oauth_client (client_id) ON DELETE SET NULL;
CREATE UNIQUE INDEX client_owner_oauth ON client (owner_id, oauth_client_id)
    WHERE oauth_client_id IS NOT NULL;
CREATE INDEX oauth_token_client ON oauth_token (client_id);
