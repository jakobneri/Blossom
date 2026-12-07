-- OAuth 2.1 Authorization Server (Spec §11): Resource-Bindung (RFC 8707),
-- Refresh-Familien ab dem Code, Client-Secrets nur als Hash.
ALTER TABLE oauth_client ADD COLUMN secret_hash BLOB;
ALTER TABLE oauth_client ADD COLUMN updated_at INTEGER;
ALTER TABLE oauth_code ADD COLUMN resource TEXT;
ALTER TABLE oauth_code ADD COLUMN family_id BLOB;
ALTER TABLE oauth_token ADD COLUMN resource TEXT;
