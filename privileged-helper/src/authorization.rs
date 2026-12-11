use linuxpilot_shared::{valid_name, valid_package_name, valid_service};
use serde::Deserialize;
use std::{
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
pub const DEFAULT_SOCKET: &str = "/run/linuxpilot/helper.sock";
fn default_admin_groups() -> Vec<String> {
    vec!["sudo".into()]
}
fn default_socket() -> PathBuf {
    DEFAULT_SOCKET.into()
}
fn enabled() -> bool {
    true
}
fn default_terminal_idle_seconds() -> u64 {
    900
}
/// Root-owned helper configuration, reloaded for every connection so that
/// changes (for example a new service allowlist) apply without a restart.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// The only uid that may connect (the API service account).
    pub api_uid: u32,
    /// Capability root for privileged chmod/chown/ACL operations.
    pub file_root: PathBuf,
    /// Units that administrators may start, stop, restart, reload, enable or disable.
    #[serde(default)]
    pub services: Vec<String>,
    /// Members of these groups may turn on administrative access.
    /// The first group is the one the "server administrator" switch manages.
    #[serde(default = "default_admin_groups")]
    pub admin_groups: Vec<String>,
    /// Accounts that may never sign in, in addition to non-root system accounts
    /// (UID below 1000). Add `"root"` here or set `allow_root_login = false` to
    /// disable direct root sign-in.
    #[serde(default)]
    pub disallowed_users: Vec<String>,
    /// Allow the `root` account (UID 0) to sign in via PAM and use administrative
    /// operations without requiring a regular `sudo` user. Enabled by default.
    #[serde(default = "enabled")]
    pub allow_root_login: bool,
    /// Allow `root` to open an interactive browser PTY terminal when both
    /// `allow_root_login` and `terminal_enabled` are true. Disabled by default.
    #[serde(default)]
    pub allow_root_terminal: bool,
    #[serde(default = "default_socket")]
    pub socket: PathBuf,
    /// Whether administrators may refresh, upgrade, install and remove APT
    /// packages. Set to false to keep package changes off this server.
    #[serde(default = "enabled")]
    pub package_management: bool,
    /// Whether administrators may change UFW firewall rules and state.
    #[serde(default = "enabled")]
    pub firewall_management: bool,
    /// Whether administrators may change managed OpenSSH server overrides.
    #[serde(default = "enabled")]
    pub ssh_management: bool,
    /// Whether administrators may make rollback-guarded runtime iproute2 network changes.
    #[serde(default = "enabled")]
    pub network_management: bool,
    /// Whether administrators may start, stop, restart, pause or remove Docker
    /// containers. Disabled by default because Docker control is root-equivalent.
    #[serde(default)]
    pub docker_management: bool,
    /// Whether administrators may create, edit, trigger or delete LinuxPilot-managed
    /// systemd timers (`linuxpilot-job-*`).
    #[serde(default = "enabled")]
    pub scheduler_management: bool,
    /// Whether administrators may mount, unmount, remount read-only, or TRIM
    /// non-protected filesystems.
    #[serde(default = "enabled")]
    pub storage_management: bool,
    /// Whether administrators may open an interactive PTY browser terminal
    /// running as their own signed-in non-root Linux account.
    #[serde(default = "enabled")]
    pub terminal_enabled: bool,
    /// Idle timeout for browser terminal sessions in seconds (60..=3600, default 900).
    #[serde(default = "default_terminal_idle_seconds")]
    pub terminal_idle_seconds: u64,
    /// Packages no transaction may remove, in addition to the built-in list
    /// (LinuxPilot, APT, dpkg, systemd, sudo, PAM, OpenSSH server and others).
    #[serde(default)]
    pub protected_packages: Vec<String>,
    /// Per-actor grants from LinuxPilot 0.1. Administrative access now follows
    /// administrator group membership; the entries are accepted and ignored so
    /// an upgraded host keeps a working helper. `linuxpilot-helper` logs a warning.
    #[serde(default, rename = "grants")]
    pub legacy_grants: Option<toml::Value>,
}
fn ensure_root_owned_ancestors(path: &Path, what: &str) -> anyhow::Result<()> {
    for p in path.ancestors().skip(1) {
        if p.as_os_str().is_empty() {
            continue;
        }
        let m = std::fs::symlink_metadata(p)?;
        anyhow::ensure!(
            m.is_dir() && m.uid() == 0 && m.mode() & 0o022 == 0,
            "{what} has an unsafe parent directory: {}",
            p.display()
        );
    }
    Ok(())
}
impl Policy {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let m = f.metadata()?;
        anyhow::ensure!(
            m.is_file() && m.uid() == 0 && m.mode() & 0o077 == 0,
            "helper policy must be root-owned, mode 0600"
        );
        ensure_root_owned_ancestors(path, "Helper policy")?;
        let mut text = String::new();
        f.by_ref().take(65537).read_to_string(&mut text)?;
        anyhow::ensure!(text.len() <= 65536, "policy too large");
        let p: Self = toml::from_str(&text)?;
        p.validate()?;
        anyhow::ensure!(
            p.file_root.is_absolute(),
            "Managed helper root must be absolute"
        );
        let root_meta = std::fs::symlink_metadata(&p.file_root)?;
        anyhow::ensure!(
            root_meta.is_dir(),
            "Managed helper root must be a directory, not a symlink"
        );
        // The API may own the leaf directory, never its parents. Otherwise it
        // could rename that directory and substitute an ambient symlink.
        ensure_root_owned_ancestors(&p.file_root, "Managed helper root")?;
        Ok(p)
    }
    /// Checks that do not touch the filesystem.
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.api_uid != 0, "API uid must not be root");
        anyhow::ensure!(
            self.admin_groups.len() <= 8 && self.admin_groups.iter().all(|g| valid_name(g)),
            "admin_groups must hold at most 8 valid group names"
        );
        anyhow::ensure!(
            self.disallowed_users.len() <= 256
                && self.disallowed_users.iter().all(|u| valid_name(u)),
            "disallowed_users must hold valid account names"
        );
        anyhow::ensure!(
            self.services.len() <= 256 && self.services.iter().all(|s| valid_service(s)),
            "services must hold valid .service unit names"
        );
        anyhow::ensure!(
            self.protected_packages.len() <= 256
                && self
                    .protected_packages
                    .iter()
                    .all(|p| valid_package_name(p)),
            "protected_packages must hold valid Debian package names"
        );
        anyhow::ensure!(
            self.socket.is_absolute()
                && self.socket.file_name().is_some()
                && self.socket.as_os_str().len() < 100,
            "socket must be an absolute path shorter than 100 bytes"
        );
        anyhow::ensure!(
            (60..=3600).contains(&self.terminal_idle_seconds),
            "terminal_idle_seconds must be between 60 and 3600 seconds"
        );
        Ok(())
    }
    /// Accounts that can never sign in, whatever PAM says.
    /// `root` is permitted by default unless `allow_root_login = false` or
    /// `"root"` is listed in `disallowed_users`.
    pub fn login_disallowed(&self, username: &str) -> bool {
        if username == "root" && !self.allow_root_login {
            return true;
        }
        self.disallowed_users.iter().any(|u| u == username)
    }
    pub fn is_admin_group(&self, group: &str) -> bool {
        self.admin_groups.iter().any(|g| g == group)
    }
}
#[cfg(test)]
pub fn test_policy(api_uid: u32, file_root: PathBuf) -> Policy {
    Policy {
        api_uid,
        file_root,
        services: vec!["nginx.service".into()],
        admin_groups: default_admin_groups(),
        disallowed_users: Vec::new(),
        allow_root_login: true,
        allow_root_terminal: false,
        socket: default_socket(),
        package_management: true,
        firewall_management: true,
        ssh_management: true,
        network_management: true,
        docker_management: false,
        scheduler_management: true,
        storage_management: true,
        terminal_enabled: true,
        terminal_idle_seconds: default_terminal_idle_seconds(),
        protected_packages: vec!["nginx".into()],
        legacy_grants: None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_follow_debian_and_validate_strictly() {
        let p: Policy = toml::from_str("api_uid = 991\nfile_root = '/srv/files'\n").unwrap();
        assert_eq!(p.admin_groups, ["sudo"]);
        assert!(!p.login_disallowed("root"));
        assert!(p.allow_root_login && !p.allow_root_terminal);
        assert!(!p.login_disallowed("alice"));
        let root_off: Policy =
            toml::from_str("api_uid = 991\nfile_root = '/srv/files'\nallow_root_login = false\n")
                .unwrap();
        assert!(!root_off.allow_root_login && !root_off.allow_root_terminal);
        assert!(root_off.login_disallowed("root"));
        root_off.validate().unwrap();
        let root_disallowed: Policy = toml::from_str(
            "api_uid = 991\nfile_root = '/srv/files'\ndisallowed_users = ['root']\n",
        )
        .unwrap();
        assert!(root_disallowed.login_disallowed("root"));
        root_disallowed.validate().unwrap();
        assert!(p.is_admin_group("sudo") && !p.is_admin_group("adm"));
        assert_eq!(p.socket, Path::new(DEFAULT_SOCKET));
        assert!(
            p.package_management
                && p.firewall_management
                && p.ssh_management
                && p.network_management
                && !p.docker_management
                && p.scheduler_management
                && p.storage_management
                && p.terminal_enabled
                && p.terminal_idle_seconds == 900
                && p.protected_packages.is_empty()
        );
        p.validate().unwrap();

        let legacy: Policy = toml::from_str(
            "api_uid = 991\nfile_root = '/srv/files'\ngrants = [{ actor = 'x', permissions = ['users.create'] }]\n",
        )
        .unwrap();
        assert!(legacy.legacy_grants.is_some());

        for bad in [
            "api_uid = 0\nfile_root = '/srv'\n",
            "api_uid = 991\nfile_root = '/srv'\nadmin_groups = ['Sudo;id']\n",
            "api_uid = 991\nfile_root = '/srv'\nservices = ['../ssh.service']\n",
            "api_uid = 991\nfile_root = '/srv'\nsocket = 'relative.sock'\n",
            "api_uid = 991\nfile_root = '/srv'\nprotected_packages = ['-oAPT::x']\n",
        ] {
            let p: Policy = toml::from_str(bad).unwrap();
            assert!(p.validate().is_err(), "{bad}");
        }
        assert!(
            toml::from_str::<Policy>("api_uid = 991\nfile_root = '/srv'\nunknown = 1\n").is_err()
        );
    }
    #[test]
    fn rejects_user_owned_policy() {
        let path = std::env::temp_dir().join(format!("linuxpilot-policy-{}", std::process::id()));
        std::fs::write(&path, "api_uid=1000\nfile_root='/tmp'\n").unwrap();
        assert!(Policy::load(&path).is_err());
        let _ = std::fs::remove_file(path);
    }
}
