use serde::Deserialize;
use std::{
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub api_uid: u32,
    pub file_root: std::path::PathBuf,
    #[serde(default)]
    pub grants: Vec<Grant>,
    #[serde(default)]
    pub services: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub actor: String,
    pub permissions: Vec<String>,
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
        // Every parent must be root-owned and not group/world writable.
        for p in path.ancestors().skip(1) {
            if p.as_os_str().is_empty() {
                continue;
            }
            let m = std::fs::symlink_metadata(p)?;
            anyhow::ensure!(
                m.is_dir() && m.uid() == 0 && m.mode() & 0o022 == 0,
                "unsafe helper policy parent"
            );
        }
        let mut text = String::new();
        f.by_ref().take(65537).read_to_string(&mut text)?;
        anyhow::ensure!(text.len() <= 65536, "policy too large");
        let p: Self = toml::from_str(&text)?;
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
        for parent in p.file_root.ancestors().skip(1) {
            let m = std::fs::symlink_metadata(parent)?;
            anyhow::ensure!(
                m.is_dir() && m.uid() == 0 && m.mode() & 0o022 == 0,
                "Managed helper root has an unsafe parent"
            );
        }
        anyhow::ensure!(p.api_uid != 0, "API uid must not be root");
        Ok(p)
    }
    pub fn authorize(&self, peer_uid: u32, actor: &str, permission: &str) -> bool {
        peer_uid == self.api_uid
            && self
                .grants
                .iter()
                .any(|g| g.actor == actor && g.permissions.iter().any(|p| p == permission))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_peer_and_independent_actor_grant() {
        let p = Policy {
            api_uid: 991,
            file_root: "/tmp".into(),
            services: vec![],
            grants: vec![Grant {
                actor: "alice".into(),
                permissions: vec!["users.create".into()],
            }],
        };
        assert!(p.authorize(991, "alice", "users.create"));
        assert!(!p.authorize(0, "alice", "users.create"));
        assert!(!p.authorize(991, "bob", "users.create"));
        assert!(!p.authorize(991, "alice", "services.manage"));
    }
    #[test]
    fn rejects_user_owned_policy() {
        let path = std::env::temp_dir().join(format!("linuxpilot-policy-{}", std::process::id()));
        std::fs::write(&path, "api_uid=1000\nfile_root='/tmp'\n").unwrap();
        assert!(Policy::load(&path).is_err());
        let _ = std::fs::remove_file(path);
    }
}
