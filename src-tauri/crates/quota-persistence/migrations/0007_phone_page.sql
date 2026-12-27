-- The optional phone page: its one settings row, and the phones paired with it.
-- A phone's key is never stored, only its SHA-256 hash.
CREATE TABLE phone_page (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    enabled         INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    port            INTEGER NOT NULL CHECK (port BETWEEN 1024 AND 65535),
    host_names_json TEXT NOT NULL,
    tailscale_login TEXT
);

CREATE TABLE paired_phones (
    id           TEXT PRIMARY KEY,
    label        TEXT NOT NULL,
    key_hash     TEXT NOT NULL UNIQUE,
    paired_at    TEXT NOT NULL,
    last_seen_at TEXT NOT NULL
);
