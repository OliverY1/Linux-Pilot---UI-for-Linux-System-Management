use serde::{Deserialize, Serialize};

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
    SetPassword {
        username: String,
        password: String,
    },
    CreateGroup {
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
}
// Password-bearing variants must stay safe even if a caller uses debug tracing.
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSignal {
    Terminate,
    Kill,
    Hangup,
}
impl Operation {
    pub fn validate_input(&self) -> Result<(), &'static str> {
        match self {
            Self::CreateUser { username }
            | Self::LockUser { username, .. }
            | Self::SetPassword { username, .. }
                if !valid_name(username) =>
            {
                return Err("Invalid account name");
            }
            Self::CreateGroup { name } if !valid_name(name) => return Err("Invalid group name"),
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
                if path.is_empty()
                    || path.len() > 4096
                    || path.contains('\0')
                    || path.starts_with('/')
                    || path
                        .split('/')
                        .any(|p| p.is_empty() || p == "." || p == "..")
                    || *mode > 0o777
                    || mode & 0o002 != 0 =>
            {
                return Err("Invalid confined path or prohibited file mode");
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
            Self::LockUser { .. } | Self::SetPassword { .. } => "users.modify",
            Self::CreateGroup { .. } | Self::GroupMember { .. } => "groups.manage",
            Self::Service { .. } => "services.manage",
            Self::Signal { .. } => "processes.manage",
            Self::Chmod { .. } => "permissions.manage",
        }
    }
    /// Safe audit summary: never include passwords, file contents, or tokens.
    pub fn target(&self) -> String {
        match self {
            Self::CreateUser { username }
            | Self::LockUser { username, .. }
            | Self::SetPassword { username, .. } => username.clone(),
            Self::CreateGroup { name } | Self::Service { name, .. } => name.clone(),
            Self::GroupMember {
                group, username, ..
            } => format!("{group}:{username}"),
            Self::Signal { pid, .. } => pid.to_string(),
            Self::Chmod { path, .. } => path.clone(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelperRequest {
    pub actor: String,
    pub operation: Operation,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct HelperResponse {
    pub ok: bool,
    pub code: String,
    pub message: String,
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
#[cfg(test)]
mod tests {
    use super::*;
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
}
