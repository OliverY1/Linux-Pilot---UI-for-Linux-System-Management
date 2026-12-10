-- Package transactions run as transient systemd units that outlive the API
-- (for example when an upgrade restarts LinuxPilot). A job remembers its unit
-- so the API can follow it again after a restart, and keeps the end of its
-- output for the administrator.
ALTER TABLE operation_jobs ADD COLUMN transaction_id TEXT;
ALTER TABLE operation_jobs ADD COLUMN output TEXT;
