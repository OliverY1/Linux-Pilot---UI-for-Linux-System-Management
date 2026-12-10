use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AclSubjectType {
    User,
    Group,
    Mask,
    Other,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AclEntry {
    pub subject_type: AclSubjectType,
    #[serde(default)]
    pub subject: Option<String>,
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

/// The only operations accepted by the privileged boundary. No shell input.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    CreateUser {
        username: String,
    },
    LockUser {
        username: String,
        locked: bool,
    },
    ModifyUser {
        username: String,
        #[serde(default)]
        shell: Option<String>,
        #[serde(default)]
        comment: Option<String>,
    },
    SetUserExpiry {
        username: String,
        #[serde(default)]
        expire_date: Option<String>,
    },
    DeleteUser {
        username: String,
        #[serde(default)]
        remove_home: bool,
    },
    SetPassword {
        username: String,
        password: String,
    },
    ListSshKeys {
        username: String,
    },
    AddSshKey {
        username: String,
        public_key: String,
    },
    RemoveSshKey {
        username: String,
        public_key: String,
    },
    /// Grants or removes server administrator rights: membership of the
    /// helper's configured administrator group (`sudo` on Debian).
    SetAdministrator {
        username: String,
        enabled: bool,
    },
    CreateGroup {
        name: String,
    },
    RenameGroup {
        name: String,
        new_name: String,
    },
    DeleteGroup {
        name: String,
    },
    GroupMember {
        group: String,
        username: String,
        add: bool,
    },
    Service {
        name: String,
        action: ServiceAction,
    },
    Signal {
        pid: u32,
        start_time: u64,
        signal: ProcessSignal,
    },
    Chmod {
        path: String,
        mode: u32,
    },
    Chown {
        path: String,
        uid: u32,
        gid: u32,
    },
    SetAcl {
        path: String,
        entries: Vec<AclEntry>,
    },
    /// An APT transaction. The helper simulates it first and refuses it if it
    /// would remove a protected package or any package not in `allow_removals`
    /// (the removals the administrator saw in the preview), then runs it as a
    /// transient systemd unit and returns its transaction id.
    Packages {
        action: PackageAction,
        #[serde(default)]
        packages: Vec<String>,
        #[serde(default)]
        allow_removals: Vec<String>,
    },
}
// Password-bearing and key-bearing variants must stay safe in debug tracing.
impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Operation")
            .field("permission", &self.permission())
            .field("target", &self.target())
            .finish_non_exhaustive()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
    Reload,
    Enable,
    Disable,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackageAction {
    /// `apt-get update`: download fresh package lists.
    Refresh,
    /// `apt-get upgrade`: upgrade installed packages; never removes or adds packages.
    Upgrade,
    /// `apt-get install`: install or upgrade the named packages.
    Install,
    /// `apt-get remove`: remove the named packages, keeping their configuration.
    Remove,
    /// `apt-get purge`: remove the named packages and their configuration.
    Purge,
    /// `dpkg --configure -a`: finish an interrupted dpkg run.
    Repair,
}
impl PackageAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refresh => "refresh",
            Self::Upgrade => "upgrade",
            Self::Install => "install",
            Self::Remove => "remove",
            Self::Purge => "purge",
            Self::Repair => "repair",
        }
    }
    /// Whether the action takes package names.
    pub fn names_packages(self) -> bool {
        matches!(self, Self::Install | Self::Remove | Self::Purge)
    }
}
/// Packages no transaction may remove: they keep LinuxPilot, package
/// management, sign-in and remote access working. The helper policy can add more.
pub const PROTECTED_PACKAGES: &[&str] = &[
    "linuxpilot",
    "apt",
    "dpkg",
    "libc6",
    "base-files",
    "base-passwd",
    "bash",
    "coreutils",
    "init",
    "init-system-helpers",
    "systemd",
    "systemd-sysv",
    "libsystemd0",
    "dbus",
    "sudo",
    "login",
    "passwd",
    "libpam0g",
    "libpam-modules",
    "libpam-modules-bin",
    "libpam-runtime",
    "openssh-server",
];
/// Most packages one transaction may name.
pub const MAX_TRANSACTION_PACKAGES: usize = 20;
/// Most removals a transaction may approve.
pub const MAX_ALLOWED_REMOVALS: usize = 500;
/// Debian package names (Debian Policy 5.6.1), optionally with an
/// architecture qualifier such as `libc6:arm64`.
pub fn valid_package_name(name: &str) -> bool {
    let (base, arch) = match name.split_once(':') {
        Some((base, arch)) => (base, Some(arch)),
        None => (name, None),
    };
    let base_ok = base.len() >= 2
        && base.len() <= 128
        && base.as_bytes()[0].is_ascii_alphanumeric()
        && base
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b));
    let arch_ok = arch.is_none_or(|a| {
        !a.is_empty()
            && a.len() <= 32
            && a.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    });
    base_ok && arch_ok
}
/// Transient unit names of package transactions: `linuxpilot-apt-` and 16
/// lowercase hex digits. Nothing else may be queried or released.
pub fn valid_transaction_id(id: &str) -> bool {
    id.strip_prefix("linuxpilot-apt-").is_some_and(|hex| {
        hex.len() == 16
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSignal {
    Terminate,
    Kill,
    Hangup,
}
pub fn valid_confined_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains('\0')
        && !path.starts_with('/')
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}
pub fn valid_shell_path(shell: &str) -> bool {
    !shell.is_empty()
        && shell.len() <= 128
        && shell.starts_with('/')
        && !shell.contains("..")
        && shell
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b))
}
pub fn valid_gecos(comment: &str) -> bool {
    comment.len() <= 128 && !comment.bytes().any(|b| b < 0x20 || b == 0x7f || b == b':')
}
pub fn valid_iso_date(date: &str) -> bool {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let Ok(year) = date[0..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = date[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = date[8..10].parse::<u32>() else {
        return false;
    };
    if !(1970..=2099).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max_day).contains(&day)
}
pub fn normalize_ssh_key(key: &str) -> Option<(String, String, Option<String>)> {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.len() > 8192 || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let key_type = parts.next()?;
    if ![
        "ssh-ed25519",
        "sk-ssh-ed25519@openssh.com",
        "ecdsa-sha2-nistp256",
        "ecdsa-sha2-nistp384",
        "ecdsa-sha2-nistp521",
        "sk-ecdsa-sha2-nistp256@openssh.com",
        "ssh-rsa",
    ]
    .contains(&key_type)
    {
        return None;
    }
    let blob = parts.next()?;
    if blob.len() < 16 || blob.len() > 4096 || !blob.len().is_multiple_of(4) {
        return None;
    }
    let trimmed_pad = blob.trim_end_matches('=');
    let pad = blob.len() - trimmed_pad.len();
    if pad > 2
        || !trimmed_pad
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    {
        return None;
    }
    let comment_parts: Vec<&str> = parts.collect();
    let comment = if comment_parts.is_empty() {
        None
    } else {
        let joined = comment_parts.join(" ");
        if joined.len() > 256 || !joined.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
            return None;
        }
        Some(joined)
    };
    Some((key_type.to_string(), blob.to_string(), comment))
}
pub fn valid_ssh_public_key(key: &str) -> bool {
    normalize_ssh_key(key).is_some()
}
pub fn valid_acl_entries(entries: &[AclEntry]) -> bool {
    if entries.is_empty() || entries.len() > 32 {
        return false;
    }
    let mut seen = HashSet::new();
    let mut has_base_user = false;
    let mut has_base_group = false;
    let mut has_other = false;
    let mut has_mask = false;
    let mut has_named = false;
    for entry in entries {
        match entry.subject_type {
            AclSubjectType::User => match &entry.subject {
                None => has_base_user = true,
                Some(s) if valid_name(s) => has_named = true,
                Some(_) => return false,
            },
            AclSubjectType::Group => match &entry.subject {
                None => has_base_group = true,
                Some(s) if valid_name(s) => has_named = true,
                Some(_) => return false,
            },
            AclSubjectType::Mask => {
                if entry.subject.is_some() {
                    return false;
                }
                has_mask = true;
            }
            AclSubjectType::Other => {
                if entry.subject.is_some() || entry.write {
                    return false;
                }
                has_other = true;
            }
        }
        let key = (
            match entry.subject_type {
                AclSubjectType::User => 0u8,
                AclSubjectType::Group => 1,
                AclSubjectType::Mask => 2,
                AclSubjectType::Other => 3,
            },
            entry.subject.as_deref().unwrap_or(""),
        );
        if !seen.insert(key) {
            return false;
        }
    }
    has_base_user && has_base_group && has_other && (!has_named || has_mask)
}
impl Operation {
    pub fn validate_input(&self) -> Result<(), &'static str> {
        match self {
            Self::CreateUser { username }
            | Self::LockUser { username, .. }
            | Self::DeleteUser { username, .. }
            | Self::SetPassword { username, .. }
            | Self::ListSshKeys { username }
            | Self::SetAdministrator { username, .. }
                if !valid_name(username) =>
            {
                return Err("Invalid account name");
            }
            Self::SetUserExpiry {
                username,
                expire_date,
            } => {
                if !valid_name(username) {
                    return Err("Invalid account name");
                }
                if let Some(d) = expire_date
                    && !valid_iso_date(d)
                {
                    return Err("Expiration date must be YYYY-MM-DD (1970–2099)");
                }
            }
            Self::AddSshKey {
                username,
                public_key,
            }
            | Self::RemoveSshKey {
                username,
                public_key,
            } => {
                if !valid_name(username) {
                    return Err("Invalid account name");
                }
                if !valid_ssh_public_key(public_key) {
                    return Err("Invalid OpenSSH public key (options are prohibited)");
                }
            }
            Self::ModifyUser {
                username,
                shell,
                comment,
            } => {
                if !valid_name(username) {
                    return Err("Invalid account name");
                }
                if shell.is_none() && comment.is_none() {
                    return Err("Specify a shell or comment to update");
                }
                if let Some(s) = shell
                    && !valid_shell_path(s)
                {
                    return Err("Invalid shell path");
                }
                if let Some(c) = comment
                    && !valid_gecos(c)
                {
                    return Err("Invalid account description");
                }
            }
            Self::CreateGroup { name } | Self::DeleteGroup { name } if !valid_name(name) => {
                return Err("Invalid group name");
            }
            Self::RenameGroup { name, new_name }
                if !valid_name(name) || !valid_name(new_name) || name == new_name =>
            {
                return Err("Provide distinct valid group names");
            }
            Self::GroupMember {
                group, username, ..
            } if !valid_name(group) || !valid_name(username) => {
                return Err("Invalid group or account name");
            }
            Self::Service { name, .. } if !valid_service(name) => {
                return Err("Invalid service name");
            }
            Self::Signal {
                pid, start_time, ..
            } if *pid <= 1 || *pid > i32::MAX as u32 || *start_time == 0 => {
                return Err("Invalid process identity");
            }
            Self::Chmod { path, mode }
                if !valid_confined_path(path) || *mode > 0o777 || mode & 0o002 != 0 =>
            {
                return Err("Invalid confined path or prohibited file mode");
            }
            Self::Chown { path, uid, gid }
                if !valid_confined_path(path)
                    || *uid == 0
                    || *gid == 0
                    || *uid >= 65534
                    || *gid >= 65534 =>
            {
                return Err("Invalid confined path or prohibited owner identity");
            }
            Self::SetAcl { path, entries }
                if !valid_confined_path(path) || !valid_acl_entries(entries) =>
            {
                return Err("Invalid confined path or prohibited POSIX ACL specification");
            }
            Self::Packages {
                action,
                packages,
                allow_removals,
            } => {
                if action.names_packages() {
                    if packages.is_empty() || packages.len() > MAX_TRANSACTION_PACKAGES {
                        return Err("Name 1 to 20 packages");
                    }
                } else if !packages.is_empty() {
                    return Err("This package action does not take package names");
                }
                if packages.iter().any(|p| !valid_package_name(p)) {
                    return Err("Invalid Debian package name");
                }
                let unique: HashSet<_> = packages.iter().collect();
                if unique.len() != packages.len() {
                    return Err("Each package may be named once");
                }
                if allow_removals.len() > MAX_ALLOWED_REMOVALS
                    || allow_removals.iter().any(|p| !valid_package_name(p))
                {
                    return Err("Invalid list of approved removals");
                }
            }
            _ => {}
        }
        if let Self::SetPassword { password, .. } = self
            && (password.len() < 12
                || password.len() > 256
                || password.contains(['\n', '\r', '\0']))
        {
            return Err("Password must be 12–256 bytes without control separators");
        }
        Ok(())
    }
    pub fn permission(&self) -> &'static str {
        match self {
            Self::CreateUser { .. } => "users.create",
            Self::LockUser { .. }
            | Self::ModifyUser { .. }
            | Self::SetUserExpiry { .. }
            | Self::SetPassword { .. }
            | Self::ListSshKeys { .. }
            | Self::AddSshKey { .. }
            | Self::RemoveSshKey { .. }
            | Self::SetAdministrator { .. } => "users.modify",
            Self::DeleteUser { .. } => "users.delete",
            Self::CreateGroup { .. }
            | Self::RenameGroup { .. }
            | Self::DeleteGroup { .. }
            | Self::GroupMember { .. } => "groups.manage",
            Self::Service { .. } => "services.manage",
            Self::Signal { .. } => "processes.manage",
            Self::Chmod { .. } | Self::Chown { .. } | Self::SetAcl { .. } => "permissions.manage",
            Self::Packages { .. } => "packages.manage",
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Self::CreateUser { .. } => "create_user",
            Self::LockUser { .. } => "lock_user",
            Self::ModifyUser { .. } => "modify_user",
            Self::SetUserExpiry { .. } => "set_user_expiry",
            Self::DeleteUser { .. } => "delete_user",
            Self::SetPassword { .. } => "set_password",
            Self::ListSshKeys { .. } => "list_ssh_keys",
            Self::AddSshKey { .. } => "add_ssh_key",
            Self::RemoveSshKey { .. } => "remove_ssh_key",
            Self::SetAdministrator { .. } => "set_administrator",
            Self::CreateGroup { .. } => "create_group",
            Self::RenameGroup { .. } => "rename_group",
            Self::DeleteGroup { .. } => "delete_group",
            Self::GroupMember { .. } => "group_member",
            Self::Service { .. } => "service",
            Self::Signal { .. } => "signal",
            Self::Chmod { .. } => "chmod",
            Self::Chown { .. } => "chown",
            Self::SetAcl { .. } => "set_acl",
            Self::Packages { action, .. } => match action {
                PackageAction::Refresh => "package_refresh",
                PackageAction::Upgrade => "package_upgrade",
                PackageAction::Install => "package_install",
                PackageAction::Remove => "package_remove",
                PackageAction::Purge => "package_purge",
                PackageAction::Repair => "package_repair",
            },
        }
    }
    /// Safe audit summary: never include passwords, file contents, or tokens.
    pub fn target(&self) -> String {
        match self {
            Self::CreateUser { username }
            | Self::LockUser { username, .. }
            | Self::ModifyUser { username, .. }
            | Self::SetUserExpiry { username, .. }
            | Self::DeleteUser { username, .. }
            | Self::SetPassword { username, .. }
            | Self::ListSshKeys { username }
            | Self::AddSshKey { username, .. }
            | Self::RemoveSshKey { username, .. }
            | Self::SetAdministrator { username, .. } => username.clone(),
            Self::CreateGroup { name }
            | Self::DeleteGroup { name }
            | Self::Service { name, .. } => name.clone(),
            Self::RenameGroup { name, new_name } => format!("{name}->{new_name}"),
            Self::GroupMember {
                group, username, ..
            } => format!("{group}:{username}"),
            Self::Signal { pid, .. } => pid.to_string(),
            Self::Chmod { path, .. } | Self::Chown { path, .. } | Self::SetAcl { path, .. } => {
                path.clone()
            }
            Self::Packages {
                action, packages, ..
            } => {
                if packages.is_empty() {
                    action.as_str().to_string()
                } else {
                    packages.join(" ")
                }
            }
        }
    }
}
/// Requests accepted on the helper socket. The helper verifies the socket
/// peer's uid before it parses any request.
///
/// Root operations are only reachable with an administrator token that the
/// helper itself issued after PAM authentication of a member of an
/// administrator group. The API cannot mint such tokens.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case", deny_unknown_fields)]
pub enum HelperRequest {
    /// Authenticate a Linux account through PAM. With `elevate`, also issue an
    /// administrator token when the account belongs to an administrator group.
    Authenticate {
        username: String,
        password: String,
        #[serde(default)]
        elevate: bool,
    },
    /// Re-authenticate a signed-in Linux account and issue an administrator token.
    Elevate { username: String, password: String },
    /// Succeeds while an administrator token is live and its account is still
    /// an administrator. The API uses it to end administrative access promptly.
    Validate { token: String },
    /// Invalidate an administrator token. Unknown tokens are ignored.
    Revoke { token: String },
    /// Non-secret configuration the API presents: the administrator groups.
    Status,
    /// Perform one typed root operation with a live administrator token.
    Operate { token: String, operation: Operation },
    /// State and output of a package transaction that `Operate` started. It
    /// needs no token: it changes nothing, and a transaction must stay
    /// observable after administrative access ends. With `release`, a finished
    /// transaction's unit is unloaded once its result has been recorded.
    PackageTransaction {
        id: String,
        #[serde(default)]
        release: bool,
    },
}
// Passwords and tokens must never reach logs through Debug formatting.
impl std::fmt::Debug for HelperRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Authenticate {
                username, elevate, ..
            } => f
                .debug_struct("Authenticate")
                .field("username", username)
                .field("elevate", elevate)
                .finish_non_exhaustive(),
            Self::Elevate { username, .. } => f
                .debug_struct("Elevate")
                .field("username", username)
                .finish_non_exhaustive(),
            Self::Validate { .. } => f.debug_struct("Validate").finish_non_exhaustive(),
            Self::Revoke { .. } => f.debug_struct("Revoke").finish_non_exhaustive(),
            Self::Status => f.write_str("Status"),
            Self::Operate { operation, .. } => f
                .debug_struct("Operate")
                .field("operation", operation)
                .finish_non_exhaustive(),
            Self::PackageTransaction { id, release } => f
                .debug_struct("PackageTransaction")
                .field("id", id)
                .field("release", release)
                .finish(),
        }
    }
}
/// A Linux account as resolved by the helper through NSS after authentication.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub username: String,
    pub uid: u32,
    pub gid: u32,
    pub groups: Vec<String>,
    /// Member of an administrator group, so it may turn on administrative access.
    pub can_administer: bool,
}
/// `data` of a successful `Authenticate` or `Elevate` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthenticationResult {
    pub identity: Identity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_token: Option<String>,
}
/// Helper error codes that the API maps to specific HTTP responses.
pub mod codes {
    pub const AUTHENTICATION_FAILED: &str = "authentication_failed";
    pub const TOO_MANY_ATTEMPTS: &str = "too_many_attempts";
    pub const PASSWORD_EXPIRED: &str = "password_expired";
    pub const NOT_ADMINISTRATOR: &str = "not_administrator";
    pub const ADMIN_SESSION_INVALID: &str = "admin_session_invalid";
    pub const OPERATION_REJECTED: &str = "operation_rejected";
}
/// Administrator tokens are 256-bit random values in lowercase hex.
pub fn valid_admin_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
/// Passwords cross the helper protocol unchanged. PAM receives them as C strings,
/// so NUL is impossible; newlines are refused to keep the PAM worker framing exact.
pub fn valid_login_password(password: &str) -> bool {
    !password.is_empty() && password.len() <= 256 && !password.contains(['\0', '\n', '\r'])
}
#[derive(Debug, Serialize, Deserialize)]
pub struct HelperResponse {
    pub ok: bool,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}
pub fn valid_service(name: &str) -> bool {
    name.ends_with(".service")
        && name.len() <= 128
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_@.-".contains(&c))
}
/// The state of a package transaction, as the helper reports it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TransactionStatus {
    /// `running`, `succeeded`, `failed` or `unknown` (no longer known to systemd,
    /// for example after a reboot).
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The end of the transaction's output, at most 16 KiB.
    pub output: String,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_never_debug_prints_secrets() {
        let request = HelperRequest::Authenticate {
            username: "alice".into(),
            password: "correct horse battery".into(),
            elevate: true,
        };
        let text = format!("{request:?}");
        assert!(text.contains("alice") && !text.contains("horse"));
        let token = "a".repeat(64);
        let operate = HelperRequest::Operate {
            token: token.clone(),
            operation: Operation::SetPassword {
                username: "bob".into(),
                password: "another-secret-value".into(),
            },
        };
        let text = format!("{operate:?}");
        assert!(!text.contains(&token) && !text.contains("another-secret"));
        assert!(valid_admin_token(&token));
        assert!(!valid_admin_token(&"A".repeat(64)));
        assert!(!valid_admin_token("abc"));
        assert!(valid_login_password("x"));
        assert!(!valid_login_password(""));
        assert!(!valid_login_password("a\nb"));
    }
    #[test]
    fn protocol_round_trips_and_rejects_unknown_fields() {
        let json = serde_json::to_string(&HelperRequest::Revoke {
            token: "b".repeat(64),
        })
        .unwrap();
        assert!(json.contains(r#""request":"revoke""#));
        assert!(serde_json::from_str::<HelperRequest>(&json).is_ok());
        assert!(
            serde_json::from_str::<HelperRequest>(
                r#"{"request":"revoke","token":"x","actor":"admin"}"#
            )
            .is_err()
        );
        let set_admin = Operation::SetAdministrator {
            username: "alice".into(),
            enabled: true,
        };
        assert!(set_admin.validate_input().is_ok());
        assert_eq!(set_admin.permission(), "users.modify");
        assert_eq!(set_admin.kind(), "set_administrator");
    }
    #[test]
    fn names_reject_injection() {
        for n in ["", "-root", "root;id", "a/b", "a\n", "Root"] {
            assert!(!valid_name(n));
        }
        assert!(valid_name("alice-2"));
        assert!(!valid_service("--help.service"));
        assert!(!valid_service("../../ssh.service"));
        assert!(valid_service("ssh.service"));
    }
    #[test]
    fn extended_operations_validate_strictly() {
        assert!(
            Operation::ModifyUser {
                username: "alice".into(),
                shell: None,
                comment: None
            }
            .validate_input()
            .is_err()
        );
        assert!(
            Operation::ModifyUser {
                username: "alice".into(),
                shell: Some("/bin/sh;id".into()),
                comment: None
            }
            .validate_input()
            .is_err()
        );
        assert!(
            Operation::ModifyUser {
                username: "alice".into(),
                shell: Some("/usr/sbin/nologin".into()),
                comment: Some("bad:colon".into())
            }
            .validate_input()
            .is_err()
        );
        assert!(
            Operation::ModifyUser {
                username: "alice".into(),
                shell: Some("/usr/sbin/nologin".into()),
                comment: Some("Operator account".into())
            }
            .validate_input()
            .is_ok()
        );
        assert!(
            Operation::Chown {
                path: "notes.txt".into(),
                uid: 0,
                gid: 1000
            }
            .validate_input()
            .is_err()
        );
        assert!(
            Operation::Chown {
                path: "../secret".into(),
                uid: 1000,
                gid: 1000
            }
            .validate_input()
            .is_err()
        );
        assert_eq!(
            Operation::DeleteUser {
                username: "alice".into(),
                remove_home: false
            }
            .permission(),
            "users.delete"
        );
    }
    #[test]
    fn package_operations_validate_strictly() {
        let op = |action, packages: &[&str], removals: &[&str]| Operation::Packages {
            action,
            packages: packages.iter().map(|p| p.to_string()).collect(),
            allow_removals: removals.iter().map(|p| p.to_string()).collect(),
        };
        assert!(
            op(PackageAction::Install, &["hello"], &[])
                .validate_input()
                .is_ok()
        );
        assert!(
            op(PackageAction::Install, &["libc6:arm64"], &[])
                .validate_input()
                .is_ok()
        );
        assert!(
            op(PackageAction::Install, &[], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Install, &["-oDebug=1"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Install, &["./local.deb"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Install, &["Hello"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Install, &["a b"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Remove, &["hello", "hello"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Upgrade, &[], &[])
                .validate_input()
                .is_ok()
        );
        assert!(
            op(PackageAction::Upgrade, &["hello"], &[])
                .validate_input()
                .is_err()
        );
        assert!(
            op(PackageAction::Refresh, &[], &["bad name"])
                .validate_input()
                .is_err()
        );
        let many: Vec<String> = (0..21).map(|i| format!("pkg{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(
            op(PackageAction::Install, &refs, &[])
                .validate_input()
                .is_err()
        );
        let install = op(PackageAction::Purge, &["hello", "sl"], &["hello"]);
        assert_eq!(install.permission(), "packages.manage");
        assert_eq!(install.kind(), "package_purge");
        assert_eq!(install.target(), "hello sl");
        assert_eq!(op(PackageAction::Refresh, &[], &[]).target(), "refresh");

        assert!(valid_transaction_id("linuxpilot-apt-0123456789abcdef"));
        for bad in [
            "linuxpilot-apt-0123456789ABCDEF",
            "linuxpilot-apt-0123",
            "ssh",
            "linuxpilot-apt-0123456789abcdef.service",
            "linuxpilot-apt-../../../../etc",
        ] {
            assert!(!valid_transaction_id(bad), "{bad}");
        }
        let request: HelperRequest = serde_json::from_str(
            r#"{"request":"package_transaction","id":"linuxpilot-apt-0123456789abcdef"}"#,
        )
        .unwrap();
        assert!(matches!(
            request,
            HelperRequest::PackageTransaction { release: false, .. }
        ));
    }
    #[test]
    fn expiry_ssh_keys_and_acl_validate_strictly() {
        assert!(valid_iso_date("2026-12-31"));
        assert!(valid_iso_date("2024-02-29"));
        assert!(!valid_iso_date("2025-02-29"));
        assert!(!valid_iso_date("2026-13-01"));
        assert!(!valid_iso_date("-flag"));

        let ed_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl alice@host";
        assert!(valid_ssh_public_key(ed_key));
        assert!(!valid_ssh_public_key(&format!(
            "command=\"/bin/sh\" {ed_key}"
        )));
        assert!(!valid_ssh_public_key(
            "ssh-ed25519 not-valid\nssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
        ));

        let valid_acl = vec![
            AclEntry {
                subject_type: AclSubjectType::User,
                subject: None,
                read: true,
                write: true,
                execute: false,
            },
            AclEntry {
                subject_type: AclSubjectType::User,
                subject: Some("alice".into()),
                read: true,
                write: false,
                execute: false,
            },
            AclEntry {
                subject_type: AclSubjectType::Group,
                subject: None,
                read: true,
                write: false,
                execute: false,
            },
            AclEntry {
                subject_type: AclSubjectType::Mask,
                subject: None,
                read: true,
                write: false,
                execute: false,
            },
            AclEntry {
                subject_type: AclSubjectType::Other,
                subject: None,
                read: false,
                write: false,
                execute: false,
            },
        ];
        assert!(valid_acl_entries(&valid_acl));
        let mut world_write = valid_acl.clone();
        world_write[4].write = true;
        assert!(!valid_acl_entries(&world_write));
    }
}
