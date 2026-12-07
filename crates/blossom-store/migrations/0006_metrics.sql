-- Statistik (ADR 0005): Rohdaten für 30 Tage, danach verdichtet auf Tageswerte.
-- Ohne Fremdschlüssel: Messwerte sollen gelöschte Clients überdauern.
CREATE TABLE metric (
    id           INTEGER PRIMARY KEY,
    owner_id     BLOB,
    ts           INTEGER NOT NULL,
    kind         TEXT NOT NULL,
    name         TEXT NOT NULL,
    client_id    BLOB,
    duration_us  INTEGER NOT NULL,
    ok           INTEGER NOT NULL,
    hits         INTEGER,
    size         INTEGER,
    extra        INTEGER,
    text         TEXT
) STRICT;
CREATE INDEX metric_ts ON metric (ts);

CREATE TABLE metric_daily (
    day              INTEGER NOT NULL,
    owner_id         BLOB,
    kind             TEXT NOT NULL,
    name             TEXT NOT NULL,
    client_id        BLOB,
    count            INTEGER NOT NULL,
    errors           INTEGER NOT NULL,
    duration_sum_us  INTEGER NOT NULL,
    duration_max_us  INTEGER NOT NULL
) STRICT;
-- NULL-Werte gelten in UNIQUE als verschieden; daher über ifnull-Ausdrücke.
CREATE UNIQUE INDEX metric_daily_key ON metric_daily (
    day, ifnull(owner_id, x''), kind, name, ifnull(client_id, x'')
);
