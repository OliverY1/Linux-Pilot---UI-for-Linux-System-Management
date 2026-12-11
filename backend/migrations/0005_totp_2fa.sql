CREATE TABLE IF NOT EXISTS user_totp (
    username TEXT PRIMARY KEY NOT NULL,
    secret_b32 TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    verified_at INTEGER,
    last_used_step INTEGER
);
CREATE TABLE IF NOT EXISTS user_recovery_codes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL,
    code_hash TEXT NOT NULL,
    used_at INTEGER,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (username) REFERENCES user_totp(username) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_recovery_user ON user_recovery_codes(username);
