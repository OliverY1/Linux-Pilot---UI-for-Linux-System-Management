//! Hand-curated OpenAPI 3.1.0 specification generated directly in Rust
//! without additional macro or code-generation dependencies.
use serde_json::{Map, Value, json};

fn op(summary: &str, permission: Option<&str>, secured: bool) -> Value {
    let mut obj = Map::new();
    obj.insert("summary".into(), json!(summary));
    if let Some(perm) = permission {
        obj.insert("x-required-permission".into(), json!(perm));
    }
    if secured {
        obj.insert(
            "security".into(),
            json!([{ "sessionCookie": [], "csrfHeader": [] }]),
        );
    }
    obj.insert(
        "responses".into(),
        json!({
            "200": { "description": "Success" },
            "401": { "$ref": "#/components/responses/Error" },
            "403": { "$ref": "#/components/responses/Error" },
        }),
    );
    Value::Object(obj)
}

fn op_body(summary: &str, permission: Option<&str>, schema_ref: &str) -> Value {
    let mut base = op(summary, permission, true);
    base.as_object_mut().unwrap().insert(
        "requestBody".into(),
        json!({
            "required": true,
            "content": {
                "application/json": {
                    "schema": { "$ref": schema_ref }
                }
            }
        }),
    );
    base
}

/// Build the OpenAPI 3.1.0 specification for `/api/v1`.
pub fn document() -> Value {
    let operation_names = [
        "create_user",
        "lock_user",
        "modify_user",
        "set_user_expiry",
        "delete_user",
        "set_password",
        "list_ssh_keys",
        "add_ssh_key",
        "remove_ssh_key",
        "set_administrator",
        "create_group",
        "rename_group",
        "delete_group",
        "group_member",
        "service",
        "signal",
        "chmod",
        "chown",
        "set_acl",
        "packages",
        "set_package_hold",
        "configure_unattended_upgrades",
        "set_apt_source",
        "storage_mount",
        "firewall",
        "ssh_config",
        "network",
        "network_profile",
        "confirm_rollback",
        "revert_rollback",
        "docker_container",
        "docker_logs",
        "scheduler_upsert",
        "scheduler_action",
    ];

    let mut paths = Map::new();
    paths.insert(
        "/healthz".into(),
        json!({
            "servers": [{ "url": "/", "description": "Root-level unauthenticated readiness probe" }],
            "get": op("Unauthenticated readiness probe returning status and LinuxPilot version", None, false)
        }),
    );
    paths.insert(
        "/auth/status".into(),
        json!({ "get": op("Authentication mode and helper socket availability", None, false) }),
    );
    paths.insert(
        "/auth/login".into(),
        json!({ "post": op("Sign in with a Linux account via PAM", None, false) }),
    );
    paths.insert(
        "/auth/me".into(),
        json!({ "get": op("Current session identity, permissions, and CSRF token", None, true) }),
    );
    paths.insert(
        "/auth/administrative".into(),
        json!({
            "post": op("Enable administrative access by re-authenticating via PAM", None, true),
            "delete": op("Drop administrative access and return to limited mode", None, true),
        }),
    );
    paths.insert(
        "/auth/logout".into(),
        json!({ "post": op("End current session and revoke administrative token", None, true) }),
    );
    paths.insert(
        "/auth/2fa".into(),
        json!({ "get": op("Two-factor authentication (TOTP) enrollment status and remaining recovery codes", None, true) }),
    );
    paths.insert(
        "/auth/2fa/setup".into(),
        json!({ "post": op("Generate a pending TOTP secret and otpauth provisioning URI", None, true) }),
    );
    paths.insert(
        "/auth/2fa/confirm".into(),
        json!({ "post": op("Verify initial TOTP code to enable 2FA and issue 8 recovery codes", None, true) }),
    );
    paths.insert(
        "/auth/2fa/disable".into(),
        json!({ "post": op("Disable TOTP 2FA after verifying Linux password and TOTP/recovery code", None, true) }),
    );
    paths.insert(
        "/auth/2fa/recovery-codes".into(),
        json!({ "post": op("Regenerate 8 single-use recovery codes using a live TOTP code", None, true) }),
    );
    paths.insert(
        "/system".into(),
        json!({ "get": op("Latest host metrics snapshot plus LinuxPilot version", Some("system.read"), true) }),
    );
    paths.insert(
        "/metrics".into(),
        json!({ "get": op("Latest host metrics sample", Some("system.read"), true) }),
    );
    paths.insert(
        "/metrics/history".into(),
        json!({ "get": op("Latest persisted historical metric samples", Some("system.read"), true) }),
    );
    paths.insert(
        "/processes".into(),
        json!({ "get": op("Snapshot of running OS processes", Some("processes.read"), true) }),
    );
    paths.insert(
        "/users".into(),
        json!({ "get": op("Local Linux account inventory", Some("users.read"), true) }),
    );
    paths.insert(
        "/users/{username}/ssh-keys".into(),
        json!({ "get": op("Authorized SSH public keys for a regular user", Some("users.modify"), true) }),
    );
    paths.insert(
        "/groups".into(),
        json!({ "get": op("Local Linux group inventory", Some("groups.read"), true) }),
    );
    paths.insert(
        "/services".into(),
        json!({ "get": op("Loaded systemd service and timer units", Some("services.read"), true) }),
    );
    paths.insert(
        "/services/{name}".into(),
        json!({ "get": op("Dependencies and unit file state for a systemd unit", Some("services.read"), true) }),
    );
    paths.insert(
        "/logs".into(),
        json!({ "get": op("Cursor-paginated systemd journal query", Some("logs.read"), true) }),
    );
    paths.insert(
        "/network".into(),
        json!({ "get": op("Network interfaces, routes, DNS, listeners, persistent backend, and pending rollback state", Some("network.read"), true) }),
    );
    paths.insert(
        "/network/profiles".into(),
        json!({ "get": op("LinuxPilot-managed persistent network profile drop-ins and pending rollback state", Some("network.read"), true) }),
    );
    paths.insert(
        "/network/profiles/preview".into(),
        json!({ "post": op("Render and preview a persistent network profile drop-in", Some("network.read"), true) }),
    );
    paths.insert(
        "/firewall".into(),
        json!({ "get": op("UFW firewall rules, defaults, and pending rollback state", Some("security.read"), true) }),
    );
    paths.insert(
        "/storage".into(),
        json!({ "get": op("Block devices, SMART health telemetry, fstab, mounts, swaps, and RAID status", Some("storage.read"), true) }),
    );
    paths.insert(
        "/packages".into(),
        json!({ "get": op("Installed dpkg package inventory", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/updates".into(),
        json!({ "get": op("Simulated APT upgrades, security classification, and reboot state", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/holds".into(),
        json!({ "get": op("Held Debian packages reported by apt-mark showhold", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/unattended-upgrades".into(),
        json!({ "get": op("Automatic unattended-upgrades configuration and timer state", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/sources".into(),
        json!({ "get": op("Configured APT repositories and source diagnostics", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/preview".into(),
        json!({ "post": op("Simulate an APT package transaction", Some("packages.read"), true) }),
    );
    paths.insert(
        "/packages/{name}".into(),
        json!({ "get": op("Detailed dpkg metadata for a package", Some("packages.read"), true) }),
    );
    paths.insert(
        "/ssh".into(),
        json!({ "get": op("Effective OpenSSH daemon configuration and managed drop-in overrides", Some("ssh.read"), true) }),
    );
    paths.insert(
        "/docker".into(),
        json!({ "get": op("Helper-backed Docker engine inventory", Some("docker.read"), true) }),
    );
    paths.insert(
        "/docker/containers/{id}/logs".into(),
        json!({ "get": op("Bounded container stdout/stderr logs", Some("docker.read"), true) }),
    );
    paths.insert(
        "/scheduler".into(),
        json!({ "get": op("Systemd timers and LinuxPilot-managed scheduled jobs", Some("scheduler.read"), true) }),
    );
    paths.insert(
        "/terminal/status".into(),
        json!({ "get": op("Browser PTY terminal policy status and helper availability", Some("system.read"), true) }),
    );
    paths.insert(
        "/security/overview".into(),
        json!({ "get": op("Deterministic security findings and UID 0 inventory", Some("security.read"), true) }),
    );
    paths.insert(
        "/files".into(),
        json!({ "get": op("List entries in managed root or user home scope", Some("files.read"), true) }),
    );
    paths.insert(
        "/files/content".into(),
        json!({
            "get": op("Read regular UTF-8 file contents and SHA-256 digest", Some("files.read"), true),
            "put": op("Write regular UTF-8 file with optimistic SHA-256 check", Some("files.write"), true),
        }),
    );
    paths.insert(
        "/files/directory".into(),
        json!({ "post": op("Create a directory inside the confined scope", Some("files.write"), true) }),
    );
    paths.insert(
        "/files/rename".into(),
        json!({ "post": op("Rename or move an entry within the confined scope", Some("files.write"), true) }),
    );
    paths.insert(
        "/files/copy".into(),
        json!({ "post": op("Copy a regular file within the confined scope", Some("files.write"), true) }),
    );
    paths.insert(
        "/files/delete".into(),
        json!({ "post": op("Delete a file, symlink, or empty directory", Some("files.write"), true) }),
    );
    paths.insert(
        "/files/download".into(),
        json!({ "get": op("Download a confined regular file", Some("files.read"), true) }),
    );
    paths.insert(
        "/files/upload".into(),
        json!({ "post": op("Upload a confined regular file", Some("files.write"), true) }),
    );
    paths.insert(
        "/files/acl".into(),
        json!({ "get": op("Inspect POSIX ACL entries on a managed file or directory", Some("files.read"), true) }),
    );
    paths.insert(
        "/files/revisions".into(),
        json!({ "get": op("List confined managed-directory file revisions for a file or folder", Some("files.read"), true) }),
    );
    paths.insert(
        "/files/revisions/{id}".into(),
        json!({ "get": op("Inspect metadata and UTF-8 content for a stored file revision", Some("files.read"), true) }),
    );
    paths.insert(
        "/files/revisions/{id}/restore".into(),
        json!({ "post": op("Restore a stored file revision into the confined managed directory", Some("files.write"), true) }),
    );
    paths.insert(
        "/operations".into(),
        json!({ "post": op_body("Execute a typed privileged helper operation synchronously", None, "#/components/schemas/OperationRequest") }),
    );
    paths.insert(
        "/operations/async".into(),
        json!({ "post": op_body("Enqueue a typed privileged helper operation into the background worker", None, "#/components/schemas/OperationRequest") }),
    );
    paths.insert(
        "/capabilities".into(),
        json!({ "get": op("Session permissions and capability availability", None, true) }),
    );
    paths.insert(
        "/openapi.json".into(),
        json!({ "get": op("OpenAPI 3.1.0 specification for LinuxPilot API v1", Some("system.read"), true) }),
    );
    paths.insert(
        "/settings".into(),
        json!({
            "get": op("Effective monitoring preferences and server configuration", Some("system.read"), true),
            "put": op_body("Update monitoring sampling and retention preferences", Some("settings.manage"), "#/components/schemas/SettingsPreferences"),
        }),
    );
    paths.insert(
        "/settings/export".into(),
        json!({ "get": op("Export sanitized configuration backup JSON bundle", Some("settings.manage"), true) }),
    );
    paths.insert(
        "/settings/validate".into(),
        json!({ "post": op_body("Validate an exported configuration backup and compute preference diff", Some("settings.manage"), "#/components/schemas/BackupBundle") }),
    );
    paths.insert(
        "/settings/restore".into(),
        json!({ "post": op_body("Restore validated monitoring preferences from a configuration backup", Some("settings.manage"), "#/components/schemas/RestoreRequest") }),
    );
    paths.insert(
        "/sessions".into(),
        json!({
            "get": op("List active sessions for the signed-in Linux account", None, true),
            "delete": op("Revoke all active sessions and administrative tokens for the signed-in account", None, true),
        }),
    );
    paths.insert(
        "/audit".into(),
        json!({ "get": op("Latest 200 hash-chained application audit log events", Some("audit.read"), true) }),
    );
    paths.insert(
        "/audit/verify".into(),
        json!({ "get": op("Verify SHA-256 audit hash-chain integrity and external sink status", Some("audit.read"), true) }),
    );
    paths.insert(
        "/audit/export".into(),
        json!({ "get": op("Download up to 10,000 chronological hash-chained audit events as JSON Lines", Some("audit.read"), true) }),
    );
    paths.insert(
        "/jobs".into(),
        json!({ "get": op("Latest 100 durable privileged operation jobs", Some("audit.read"), true) }),
    );
    paths.insert(
        "/jobs/{id}".into(),
        json!({ "get": op("Detailed status and output for one operation job", None, true) }),
    );
    paths.insert(
        "/ws/metrics".into(),
        json!({ "get": op("WebSocket stream of live Metrics snapshots", Some("system.read"), true) }),
    );
    paths.insert(
        "/ws/logs".into(),
        json!({ "get": op("WebSocket stream of filtered journalctl entries", Some("logs.read"), true) }),
    );
    paths.insert(
        "/ws/jobs".into(),
        json!({ "get": op("WebSocket stream of live privileged operation job updates and package transaction output", None, true) }),
    );
    paths.insert(
        "/ws/terminal".into(),
        json!({ "get": op("WebSocket bridge to a restricted non-root helper POSIX PTY session", Some("terminal.access"), true) }),
    );

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "LinuxPilot API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Single-host Linux server administration API backed by an unprivileged Axum service and a root privileged helper.",
            "license": {
                "name": "MIT"
            }
        },
        "servers": [{ "url": "/api/v1" }],
        "paths": Value::Object(paths),
        "components": {
            "securitySchemes": {
                "sessionCookie": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": "linuxpilot_session"
                },
                "csrfHeader": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "X-CSRF-Token"
                }
            },
            "responses": {
                "Error": {
                    "description": "Structured API error envelope",
                    "content": {
                        "application/json": {
                            "schema": { "$ref": "#/components/schemas/ErrorEnvelope" }
                        }
                    }
                }
            },
            "schemas": {
                "ErrorEnvelope": {
                    "type": "object",
                    "required": ["error"],
                    "properties": {
                        "error": {
                            "type": "object",
                            "required": ["code", "message"],
                            "properties": {
                                "code": { "type": "string" },
                                "message": { "type": "string" }
                            }
                        }
                    }
                },
                "Operation": {
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": {
                            "type": "string",
                            "enum": operation_names.as_slice()
                        },
                        "recursive": {
                            "type": "boolean",
                            "description": "Applies confined chmod, chown, or set_acl operations recursively to contained files and subdirectories."
                        }
                    }
                },
                "OperationRequest": {
                    "type": "object",
                    "required": ["operation", "confirmed"],
                    "properties": {
                        "operation": { "$ref": "#/components/schemas/Operation" },
                        "confirmed": { "type": "boolean" }
                    }
                },
                "SettingsPreferences": {
                    "type": "object",
                    "required": ["sample_seconds", "retention_days"],
                    "properties": {
                        "sample_seconds": { "type": "integer", "minimum": 2, "maximum": 60 },
                        "retention_days": { "type": "integer", "minimum": 1, "maximum": 30 }
                    }
                },
                "BackupBundle": {
                    "type": "object",
                    "properties": {
                        "schema_version": { "type": "integer", "enum": [1, 2] },
                        "version": { "type": "string" },
                        "exported_at": { "type": "integer" },
                        "authentication": { "type": "string" },
                        "note": { "type": "string" },
                        "preferences": { "$ref": "#/components/schemas/SettingsPreferences" },
                        "configuration": { "type": "object" },
                        "helper_policy": { "type": ["object", "null"] }
                    }
                },
                "BackupValidationResult": {
                    "type": "object",
                    "required": ["valid", "changes", "warnings", "restorable_keys"],
                    "properties": {
                        "valid": { "type": "boolean" },
                        "changes": { "type": "array", "items": { "type": "object" } },
                        "warnings": { "type": "array", "items": { "type": "string" } },
                        "restorable_keys": { "type": "array", "items": { "type": "string" } }
                    }
                },
                "RestoreRequest": {
                    "type": "object",
                    "required": ["backup", "confirmed"],
                    "properties": {
                        "backup": { "$ref": "#/components/schemas/BackupBundle" },
                        "confirmed": { "type": "boolean" }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::document;

    #[test]
    fn generates_valid_openapi_31_document_with_core_paths() {
        let doc = document();
        assert_eq!(doc["openapi"], "3.1.0");
        assert_eq!(doc["info"]["title"], "LinuxPilot API");
        let paths = doc["paths"].as_object().unwrap();
        assert!(paths.len() >= 45);
        for required in [
            "/auth/login",
            "/openapi.json",
            "/packages/holds",
            "/packages/unattended-upgrades",
            "/network/profiles",
            "/network/profiles/preview",
            "/files/revisions",
            "/files/revisions/{id}",
            "/files/revisions/{id}/restore",
            "/settings/export",
            "/settings/validate",
            "/settings/restore",
            "/ws/terminal",
        ] {
            assert!(paths.contains_key(required), "missing path {required}");
        }
        let op_enum = doc["components"]["schemas"]["Operation"]["properties"]["operation"]["enum"]
            .as_array()
            .unwrap();
        for op_name in [
            "set_package_hold",
            "configure_unattended_upgrades",
            "network_profile",
        ] {
            assert!(
                op_enum.iter().any(|v| v == op_name),
                "missing operation {op_name}"
            );
        }
    }
}
