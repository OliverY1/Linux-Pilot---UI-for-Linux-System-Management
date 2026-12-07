CREATE TABLE operation_jobs (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    permission TEXT NOT NULL,
    operation TEXT NOT NULL,
    target TEXT NOT NULL,
    status TEXT NOT NULL,
    code TEXT,
    message TEXT,
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);
CREATE INDEX operation_jobs_time ON operation_jobs(created_at DESC);

