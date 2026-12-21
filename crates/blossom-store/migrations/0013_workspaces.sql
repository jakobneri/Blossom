-- Blossom Business B0 (ADR 0021, business-spec §4): Workspaces, Memberships, Identitäten.
--
-- Der persönliche Workspace eines Nutzers trägt dieselbe ID wie der Nutzer. Die Spalten
-- `owner_id` der Inhaltstabellen enthalten damit bereits die `workspace_id`, es wird nichts
-- umgeschrieben. Ihre Fremdschlüssel auf `user` fallen mit den Team-Workspaces (B3) weg.

CREATE TABLE workspace (
    id             BLOB PRIMARY KEY,
    kind           TEXT NOT NULL CHECK (kind IN ('personal', 'team')),
    name           TEXT NOT NULL,
    slug           TEXT NOT NULL UNIQUE,
    owner_user_id  BLOB REFERENCES user (id),
    created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE membership (
    workspace_id  BLOB NOT NULL REFERENCES workspace (id),
    user_id       BLOB NOT NULL REFERENCES user (id),
    role          TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member', 'guest')),
    status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('invited', 'active', 'suspended')),
    joined_at     INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, user_id)
) STRICT;
CREATE INDEX membership_user ON membership (user_id);

CREATE TABLE identity (
    id              BLOB PRIMARY KEY,
    user_id         BLOB NOT NULL REFERENCES user (id),
    provider        TEXT NOT NULL,
    subject         TEXT NOT NULL,
    email           TEXT,
    email_verified  INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,
    UNIQUE (provider, subject)
) STRICT;
CREATE INDEX identity_user ON identity (user_id);

-- Bestandsnutzer: persönlicher Workspace (gleiche ID), Owner-Membership, Google-Identität.
INSERT INTO workspace (id, kind, name, slug, owner_user_id, created_at)
    SELECT id, 'personal', COALESCE(name, email), lower(hex(id)), id, created_at FROM user;
INSERT INTO membership (workspace_id, user_id, role, status, joined_at)
    SELECT id, id, 'owner', 'active', created_at FROM user;
INSERT INTO identity (id, user_id, provider, subject, email, email_verified, created_at)
    SELECT id, id, 'google', google_sub, email, 1, created_at
    FROM user WHERE google_sub IS NOT NULL;
