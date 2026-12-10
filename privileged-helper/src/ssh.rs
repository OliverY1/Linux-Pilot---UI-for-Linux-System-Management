//! OpenSSH daemon (`sshd`) inspection and rollback-guarded configuration for
//! Debian and Ubuntu servers.
//!
//! LinuxPilot reads effective settings from `sshd -T` and writes managed
//! overrides to `/etc/ssh/sshd_config.d/00-linuxpilot.conf` (in OpenSSH the
//! first matching directive wins, so `00-` takes precedence over distribution
//! and cloud-init drop-ins like `50-cloud-init.conf`). Every write is verified
//! with `sshd -t` before reloading and guarded by a timed automatic rollback.
use crate::{
    authorization::Policy,
    rollback::{self, RollbackPayload},
};
use linuxpilot_shared::{
    PendingRollback, PermitRootLogin, RollbackDomain, SshConfigUpdate, valid_name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

const SSHD: &str = "/usr/sbin/sshd";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const MAIN_CONFIG: &str = "/etc/ssh/sshd_config";
const DROPIN_DIR: &str = "/etc/ssh/sshd_config.d";
pub const MANAGED_DROPIN: &str = "/etc/ssh/sshd_config.d/00-linuxpilot.conf";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct EffectiveSshConfig {
    pub ports: Vec<u16>,
    pub permit_root_login: String,
    pub password_authentication: bool,
    pub pubkey_authentication: bool,
    pub permit_empty_passwords: bool,
    pub max_auth_tries: u8,
    pub login_grace_time: u16,
    pub x11_forwarding: bool,
    pub allow_users: Vec<String>,
    pub allow_groups: Vec<String>,
}

async fn run_cmd(path: &str, args: &[&str]) -> anyhow::Result<(bool, String, String)> {
    let output = tokio::time::timeout(
        Duration::from_secs(15),
        Command::new(path)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    ))
}

async fn unit_is_active(unit: &str) -> bool {
    run_cmd(SYSTEMCTL, &["is-active", "--quiet", unit])
        .await
        .is_ok_and(|(ok, _, _)| ok)
}

async fn unit_is_loaded(unit: &str) -> bool {
    run_cmd(SYSTEMCTL, &["show", "-p", "LoadState", "--value", unit])
        .await
        .is_ok_and(|(ok, out, _)| ok && out.trim() == "loaded")
}

/// Detect the OpenSSH systemd service unit and Ubuntu 24.04+ socket activation.
async fn detect_ssh_units() -> (Option<String>, bool, bool) {
    let socket_activated = unit_is_active("ssh.socket").await;
    for candidate in ["ssh.service", "sshd.service"] {
        if unit_is_active(candidate).await {
            return (Some(candidate.into()), true, socket_activated);
        }
    }
    for candidate in ["ssh.service", "sshd.service"] {
        if unit_is_loaded(candidate).await {
            return (Some(candidate.into()), false, socket_activated);
        }
    }
    (None, false, socket_activated)
}

/// Check whether `/etc/ssh/sshd_config` includes `/etc/ssh/sshd_config.d/*.conf`.
pub fn config_includes_dropins(main_config: &str) -> bool {
    main_config.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            return false;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(keyword) = parts.next() else {
            return false;
        };
        if !keyword.eq_ignore_ascii_case("include") {
            return false;
        }
        parts.any(|pattern| {
            pattern == "/etc/ssh/sshd_config.d/*.conf"
                || pattern == "sshd_config.d/*.conf"
                || pattern == "/etc/ssh/sshd_config.d/*"
        })
    })
}

pub fn has_match_blocks(texts: &[&str]) -> bool {
    texts.iter().any(|text| {
        text.lines().any(|line| {
            let trimmed = line.trim();
            !trimmed.starts_with('#')
                && trimmed
                    .split_whitespace()
                    .next()
                    .is_some_and(|k| k.eq_ignore_ascii_case("match"))
        })
    })
}

fn check_dropin_dir(dir: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    if !meta.is_dir() {
        return false;
    }
    if unsafe { libc::geteuid() } == 0 {
        return meta.uid() == 0 && meta.permissions().mode() & 0o022 == 0;
    }
    true
}

fn parse_yes_no(val: &str) -> Option<bool> {
    match val.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" => Some(true),
        "no" | "false" => Some(false),
        _ => None,
    }
}

/// Parse `sshd -T` output into structured effective settings.
pub fn parse_sshd_t(output: &str) -> EffectiveSshConfig {
    let mut cfg = EffectiveSshConfig {
        permit_root_login: "prohibit-password".into(),
        password_authentication: true,
        pubkey_authentication: true,
        permit_empty_passwords: false,
        max_auth_tries: 6,
        login_grace_time: 120,
        x11_forwarding: false,
        ..Default::default()
    };
    for line in output.lines() {
        let trimmed = line.trim();
        let Some((key, val)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let val = val.trim();
        match key.to_ascii_lowercase().as_str() {
            "port" => {
                if let Ok(p) = val.parse::<u16>()
                    && p > 0
                    && !cfg.ports.contains(&p)
                {
                    cfg.ports.push(p);
                }
            }
            "permitrootlogin" => cfg.permit_root_login = val.to_ascii_lowercase(),
            "passwordauthentication" => {
                if let Some(b) = parse_yes_no(val) {
                    cfg.password_authentication = b;
                }
            }
            "pubkeyauthentication" => {
                if let Some(b) = parse_yes_no(val) {
                    cfg.pubkey_authentication = b;
                }
            }
            "permitemptypasswords" => {
                if let Some(b) = parse_yes_no(val) {
                    cfg.permit_empty_passwords = b;
                }
            }
            "maxauthtries" => {
                if let Ok(n) = val.parse::<u8>() {
                    cfg.max_auth_tries = n;
                }
            }
            "logingracetime" => {
                let digits = val.trim_end_matches('s');
                if let Ok(n) = digits.parse::<u16>() {
                    cfg.login_grace_time = n;
                }
            }
            "x11forwarding" => {
                if let Some(b) = parse_yes_no(val) {
                    cfg.x11_forwarding = b;
                }
            }
            "allowusers" => {
                cfg.allow_users = val.split_whitespace().map(String::from).collect();
            }
            "allowgroups" => {
                cfg.allow_groups = val.split_whitespace().map(String::from).collect();
            }
            _ => {}
        }
    }
    if cfg.ports.is_empty() {
        cfg.ports.push(22);
    }
    cfg
}

/// Render `/etc/ssh/sshd_config.d/00-linuxpilot.conf`, or `None` when all
/// overrides are cleared.
pub fn render_dropin(settings: &SshConfigUpdate) -> Option<String> {
    if settings.is_empty() {
        return None;
    }
    let mut lines = vec![
        "# Managed by LinuxPilot. Do not edit by hand.".to_string(),
        "# OpenSSH uses the first matching directive, so 00-linuxpilot.conf overrides later drop-ins.".to_string(),
    ];
    if let Some(port) = settings.port {
        lines.push(format!("Port {port}"));
    }
    if let Some(root) = settings.permit_root_login {
        lines.push(format!("PermitRootLogin {}", root.as_sshd_value()));
    }
    if let Some(pw) = settings.password_authentication {
        lines.push(format!(
            "PasswordAuthentication {}",
            if pw { "yes" } else { "no" }
        ));
    }
    if let Some(pk) = settings.pubkey_authentication {
        lines.push(format!(
            "PubkeyAuthentication {}",
            if pk { "yes" } else { "no" }
        ));
    }
    if let Some(empty) = settings.permit_empty_passwords {
        lines.push(format!(
            "PermitEmptyPasswords {}",
            if empty { "yes" } else { "no" }
        ));
    }
    if let Some(tries) = settings.max_auth_tries {
        lines.push(format!("MaxAuthTries {tries}"));
    }
    if let Some(grace) = settings.login_grace_time {
        lines.push(format!("LoginGraceTime {grace}"));
    }
    if let Some(x11) = settings.x11_forwarding {
        lines.push(format!("X11Forwarding {}", if x11 { "yes" } else { "no" }));
    }
    if let Some(users) = &settings.allow_users {
        lines.push(format!("AllowUsers {}", users.join(" ")));
    }
    if let Some(groups) = &settings.allow_groups {
        lines.push(format!("AllowGroups {}", groups.join(" ")));
    }
    lines.push(String::new());
    Some(lines.join("\n"))
}

/// Parse an existing `00-linuxpilot.conf` back into `SshConfigUpdate`.
pub fn parse_dropin(content: &str) -> SshConfigUpdate {
    let mut out = SshConfigUpdate::default();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let val = val.trim();
        match key.to_ascii_lowercase().as_str() {
            "port" => out.port = val.parse::<u16>().ok().filter(|&p| p > 0),
            "permitrootlogin" => out.permit_root_login = PermitRootLogin::from_sshd_value(val),
            "passwordauthentication" => out.password_authentication = parse_yes_no(val),
            "pubkeyauthentication" => out.pubkey_authentication = parse_yes_no(val),
            "permitemptypasswords" => out.permit_empty_passwords = parse_yes_no(val),
            "maxauthtries" => out.max_auth_tries = val.parse::<u8>().ok(),
            "logingracetime" => {
                out.login_grace_time = val.trim_end_matches('s').parse::<u16>().ok();
            }
            "x11forwarding" => out.x11_forwarding = parse_yes_no(val),
            "allowusers" => {
                let list: Vec<String> = val
                    .split_whitespace()
                    .filter(|u| valid_name(u))
                    .map(String::from)
                    .collect();
                if !list.is_empty() {
                    out.allow_users = Some(list);
                }
            }
            "allowgroups" => {
                let list: Vec<String> = val
                    .split_whitespace()
                    .filter(|g| valid_name(g))
                    .map(String::from)
                    .collect();
                if !list.is_empty() {
                    out.allow_groups = Some(list);
                }
            }
            _ => {}
        }
    }
    out
}

fn summarize_update(settings: &SshConfigUpdate) -> String {
    if settings.is_empty() {
        return "Clear LinuxPilot SSH overrides (restore system defaults)".into();
    }
    let mut parts = Vec::new();
    if let Some(p) = settings.port {
        parts.push(format!("Port={p}"));
    }
    if let Some(r) = settings.permit_root_login {
        parts.push(format!("PermitRootLogin={}", r.as_sshd_value()));
    }
    if let Some(v) = settings.password_authentication {
        parts.push(format!("PasswordAuth={}", if v { "yes" } else { "no" }));
    }
    if let Some(v) = settings.pubkey_authentication {
        parts.push(format!("PubkeyAuth={}", if v { "yes" } else { "no" }));
    }
    if let Some(v) = settings.max_auth_tries {
        parts.push(format!("MaxAuthTries={v}"));
    }
    if let Some(v) = settings.login_grace_time {
        parts.push(format!("LoginGraceTime={v}s"));
    }
    if let Some(v) = settings.x11_forwarding {
        parts.push(format!("X11Forwarding={}", if v { "yes" } else { "no" }));
    }
    if settings.allow_users.is_some() {
        parts.push("AllowUsers".into());
    }
    if settings.allow_groups.is_some() {
        parts.push("AllowGroups".into());
    }
    if let Some(v) = settings.permit_empty_passwords {
        parts.push(format!("EmptyPasswords={}", if v { "yes" } else { "no" }));
    }
    format!("Update SSH overrides: {}", parts.join(", "))
}

async fn read_effective_config() -> anyhow::Result<EffectiveSshConfig> {
    let (ok, stdout, stderr) = run_cmd(SSHD, &["-T"]).await?;
    if ok {
        return Ok(parse_sshd_t(&stdout));
    }
    // Configs containing `Match` blocks require `-C` connection context for `-T`.
    let (ok2, stdout2, stderr2) = run_cmd(
        SSHD,
        &["-T", "-C", "user=root,host=localhost,addr=127.0.0.1"],
    )
    .await?;
    if ok2 {
        return Ok(parse_sshd_t(&stdout2));
    }
    let detail = if !stderr2.trim().is_empty() {
        stderr2.trim().to_string()
    } else {
        stderr.trim().to_string()
    };
    anyhow::bail!("sshd -T failed: {detail}");
}

async fn validate_sshd_config() -> anyhow::Result<()> {
    let (ok, _stdout, stderr) = run_cmd(SSHD, &["-t"]).await?;
    if !ok {
        let detail = stderr.trim();
        anyhow::bail!(
            "OpenSSH rejected the configuration (sshd -t): {}",
            if detail.is_empty() {
                "syntax or option validation error"
            } else {
                detail
            }
        );
    }
    Ok(())
}

async fn reload_ssh_service(
    service_unit: Option<&str>,
    service_active: bool,
) -> anyhow::Result<()> {
    if !service_active {
        return Ok(());
    }
    let Some(unit) = service_unit else {
        return Ok(());
    };
    let (ok, _stdout, stderr) = run_cmd(SYSTEMCTL, &["reload", "--", unit]).await?;
    if !ok {
        anyhow::bail!("Failed to reload {unit}: {}", stderr.trim());
    }
    Ok(())
}

fn write_or_remove_dropin(content: Option<&str>) -> anyhow::Result<()> {
    let path = Path::new(MANAGED_DROPIN);
    match content {
        Some(text) => rollback::write_atomic(path, text, 0o644),
        None => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        },
    }
}

/// Read-only OpenSSH server status returned by `HelperRequest::SshStatus`.
pub async fn status(policy: &Policy) -> anyhow::Result<Value> {
    if !Path::new(SSHD).is_file() || !Path::new(MAIN_CONFIG).is_file() {
        return Ok(json!({
            "installed": false,
            "management": policy.ssh_management,
            "reason": "OpenSSH server (openssh-server) is not installed on this host.",
            "pending_rollback": rollback::pending(RollbackDomain::Ssh),
        }));
    }
    let main_config = std::fs::read_to_string(MAIN_CONFIG).unwrap_or_default();
    let dropin_dir_ok = check_dropin_dir(Path::new(DROPIN_DIR));
    let dropin_supported = dropin_dir_ok && config_includes_dropins(&main_config);

    let mut dropin_files = Vec::new();
    let mut dropin_contents = Vec::new();
    if let Ok(entries) = std::fs::read_dir(DROPIN_DIR) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".conf") {
                if let Ok(text) = std::fs::read_to_string(entry.path()) {
                    dropin_contents.push(text);
                }
                dropin_files.push(name);
            }
        }
        dropin_files.sort();
    }
    let mut all_texts = vec![main_config.as_str()];
    all_texts.extend(dropin_contents.iter().map(String::as_str));
    let match_blocks = has_match_blocks(&all_texts);

    let managed_text = std::fs::read_to_string(MANAGED_DROPIN).ok();
    let managed = managed_text
        .as_deref()
        .map(parse_dropin)
        .unwrap_or_default();
    let (service_unit, service_active, socket_activated) = detect_ssh_units().await;
    let (effective, effective_error) = match read_effective_config().await {
        Ok(cfg) => (Some(cfg), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let pending: Option<PendingRollback> = rollback::pending(RollbackDomain::Ssh);
    Ok(json!({
        "installed": true,
        "source": MAIN_CONFIG,
        "managed_file": MANAGED_DROPIN,
        "managed_exists": managed_text.is_some(),
        "dropin_supported": dropin_supported,
        "dropin_files": dropin_files,
        "match_blocks": match_blocks,
        "service_unit": service_unit,
        "service_active": service_active,
        "socket_activated": socket_activated,
        "effective": effective,
        "effective_error": effective_error,
        "managed": managed,
        "management": policy.ssh_management,
        "pending_rollback": pending,
    }))
}

/// Apply typed OpenSSH overrides to `00-linuxpilot.conf`, verify with `sshd -t`,
/// reload sshd, and arm the timed dead-man's-switch rollback.
pub async fn apply(
    settings: &SshConfigUpdate,
    rollback_seconds: Option<u32>,
    policy: &Policy,
) -> anyhow::Result<Value> {
    anyhow::ensure!(
        policy.ssh_management,
        "SSH daemon management is turned off in the helper policy"
    );
    anyhow::ensure!(
        Path::new(SSHD).is_file() && Path::new(MAIN_CONFIG).is_file(),
        "OpenSSH server is not installed on this host"
    );
    let main_config = std::fs::read_to_string(MAIN_CONFIG)?;
    anyhow::ensure!(
        check_dropin_dir(Path::new(DROPIN_DIR)) && config_includes_dropins(&main_config),
        "/etc/ssh/sshd_config does not include /etc/ssh/sshd_config.d/*.conf or the drop-in directory is unsafe"
    );
    anyhow::ensure!(
        rollback::pending(RollbackDomain::Ssh).is_none(),
        "An SSH configuration change is awaiting confirmation. Confirm or revert it before making another change."
    );
    let timeout_seconds = rollback::clamp_timeout(rollback_seconds)?;
    let (service_unit, service_active, socket_activated) = detect_ssh_units().await;
    anyhow::ensure!(
        !(socket_activated && settings.port.is_some()),
        "SSH listening port is managed by ssh.socket on this host. Clear the Port override or configure ssh.socket directly."
    );

    let previous_dropin = match std::fs::read_to_string(MANAGED_DROPIN) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let next_dropin = render_dropin(settings);
    write_or_remove_dropin(next_dropin.as_deref())?;

    if let Err(err) = validate_sshd_config().await {
        let _ = write_or_remove_dropin(previous_dropin.as_deref());
        return Err(err);
    }
    if let Err(err) = reload_ssh_service(service_unit.as_deref(), service_active).await {
        let _ = write_or_remove_dropin(previous_dropin.as_deref());
        let _ = reload_ssh_service(service_unit.as_deref(), service_active).await;
        return Err(err);
    }

    let summary = summarize_update(settings);
    let payload = RollbackPayload::Ssh {
        previous_dropin: previous_dropin.clone(),
        service_unit: service_unit.clone(),
        service_active,
    };
    let pending = match rollback::arm(RollbackDomain::Ssh, summary, timeout_seconds, payload).await
    {
        Ok(p) => p,
        Err(err) => {
            let _ = restore(
                previous_dropin.as_deref(),
                service_unit.as_deref(),
                service_active,
            )
            .await;
            return Err(err);
        }
    };
    let current = status(policy).await.ok();
    Ok(json!({
        "pending_rollback": pending,
        "status": current,
    }))
}

/// Restore `00-linuxpilot.conf` from a rollback snapshot and reload sshd.
pub async fn restore(
    previous_dropin: Option<&str>,
    service_unit: Option<&str>,
    service_active: bool,
) -> anyhow::Result<()> {
    write_or_remove_dropin(previous_dropin)?;
    validate_sshd_config().await?;
    reload_ssh_service(service_unit, service_active).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sshd_t_output_accurately() {
        let sample = "\
port 22
port 2222
permitrootlogin prohibit-password
passwordauthentication no
pubkeyauthentication yes
permitemptypasswords no
maxauthtries 4
logingracetime 30
x11forwarding no
allowusers alice bob
allowgroups sudo sshusers
";
        let cfg = parse_sshd_t(sample);
        assert_eq!(cfg.ports, vec![22, 2222]);
        assert_eq!(cfg.permit_root_login, "prohibit-password");
        assert!(!cfg.password_authentication);
        assert!(cfg.pubkey_authentication);
        assert!(!cfg.permit_empty_passwords);
        assert_eq!(cfg.max_auth_tries, 4);
        assert_eq!(cfg.login_grace_time, 30);
        assert!(!cfg.x11_forwarding);
        assert_eq!(cfg.allow_users, vec!["alice", "bob"]);
        assert_eq!(cfg.allow_groups, vec!["sudo", "sshusers"]);
    }

    #[test]
    fn renders_and_parses_dropin_roundtrip() {
        assert!(render_dropin(&SshConfigUpdate::default()).is_none());

        let update = SshConfigUpdate {
            port: Some(2222),
            permit_root_login: Some(PermitRootLogin::No),
            password_authentication: Some(false),
            pubkey_authentication: Some(true),
            permit_empty_passwords: Some(false),
            max_auth_tries: Some(3),
            login_grace_time: Some(45),
            x11_forwarding: Some(false),
            allow_users: Some(vec!["alice".into(), "bob".into()]),
            allow_groups: Some(vec!["sudo".into()]),
        };
        let rendered = render_dropin(&update).unwrap();
        assert!(rendered.contains("Port 2222\n"));
        assert!(rendered.contains("PermitRootLogin no\n"));
        assert!(rendered.contains("PasswordAuthentication no\n"));
        assert!(rendered.contains("AllowUsers alice bob\n"));
        assert!(rendered.contains("AllowGroups sudo\n"));
        assert_eq!(parse_dropin(&rendered), update);
    }

    #[test]
    fn detects_dropin_includes_and_match_blocks() {
        assert!(config_includes_dropins(
            "# comment\nInclude /etc/ssh/sshd_config.d/*.conf\nPort 22\n"
        ));
        assert!(!config_includes_dropins(
            "# Include /etc/ssh/sshd_config.d/*.conf\nPort 22\n"
        ));
        assert!(has_match_blocks(&[
            "Port 22\nMatch User backup\n\tForceCommand internal-sftp\n"
        ]));
        assert!(!has_match_blocks(&["# Match User foo\nPort 22\n"]));
    }
}
