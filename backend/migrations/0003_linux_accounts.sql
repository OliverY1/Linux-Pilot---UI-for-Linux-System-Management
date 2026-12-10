-- LinuxPilot signs in with Linux accounts through PAM, as Cockpit does.
-- Application accounts, their roles and their sessions are removed; audit
-- history and operation jobs are kept. Administrative access is a per-session
-- state held by the privileged helper and never stored in this database.
DROP TABLE sessions;
DROP TABLE role_permissions;
DROP TABLE users;
DROP TABLE roles;
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    username TEXT NOT NULL,
    uid INTEGER NOT NULL,
    can_administer INTEGER NOT NULL,
    csrf TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_expiry ON sessions(expires_at);
CREATE INDEX sessions_user ON sessions(username, expires_at);
