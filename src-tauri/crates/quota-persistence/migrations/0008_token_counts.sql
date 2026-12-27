-- Counted tokens, apart from every allowance. A NULL count is unknown.
-- No row holds a path or any text of a conversation: files and records are
-- known by a hash. The one exception is the list of folders the person chose.
CREATE TABLE usage_logs (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    enabled      INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    folders_json TEXT NOT NULL
);

CREATE TABLE usage_files (
    source      TEXT NOT NULL,
    file_key    TEXT NOT NULL,
    size        INTEGER NOT NULL,
    modified_ms INTEGER NOT NULL,
    next_offset INTEGER NOT NULL,
    PRIMARY KEY (source, file_key)
) WITHOUT ROWID;

-- Kept only while a log could still repeat them, so each is counted once.
CREATE TABLE usage_records (
    source        TEXT NOT NULL,
    record_key    TEXT NOT NULL,
    day           TEXT NOT NULL,
    model         TEXT NOT NULL,
    total         INTEGER,
    input         INTEGER,
    output        INTEGER,
    cached        INTEGER,
    cache_written INTEGER,
    PRIMARY KEY (source, record_key)
) WITHOUT ROWID;

-- The daily totals outlive the logs and the records above. An empty model is
-- one the source did not name.
CREATE TABLE usage_days (
    source        TEXT NOT NULL,
    day           TEXT NOT NULL,
    model         TEXT NOT NULL,
    total         INTEGER,
    input         INTEGER,
    output        INTEGER,
    cached        INTEGER,
    cache_written INTEGER,
    PRIMARY KEY (source, day, model)
) WITHOUT ROWID;

CREATE TABLE usage_accounts (
    account_id TEXT PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    scope      TEXT NOT NULL,
    through    TEXT NOT NULL,
    lifetime   INTEGER,
    read_at    TEXT NOT NULL
);

CREATE TABLE usage_account_days (
    account_id    TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    day           TEXT NOT NULL,
    model         TEXT NOT NULL,
    total         INTEGER,
    input         INTEGER,
    output        INTEGER,
    cached        INTEGER,
    cache_written INTEGER,
    PRIMARY KEY (account_id, day, model)
) WITHOUT ROWID;

-- An account whose token counts need a key of their own. The key itself is in
-- the system credential store.
CREATE TABLE usage_keys (
    account_id TEXT PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    scope      TEXT NOT NULL
);
