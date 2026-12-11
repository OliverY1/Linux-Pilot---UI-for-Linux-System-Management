//! Administrator tokens and failed-authentication throttling.
//!
//! Tokens live only in this root process. A restart of the helper revokes
//! every administrative session; users then turn administrative access on again.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
/// Matches the API's fixed session lifetime.
pub const ADMIN_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);
const MAX_GRANTS: usize = 1024;
const FAILURE_WINDOW: Duration = Duration::from_secs(5 * 60);
const MAX_FAILURES: u32 = 10;
const MAX_TRACKED_NAMES: usize = 4096;

pub fn random_token() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    let mut filled = 0;
    while filled < bytes.len() {
        // SAFETY: writes at most the remaining length into the buffer.
        let n = unsafe {
            libc::getrandom(bytes[filled..].as_mut_ptr().cast(), bytes.len() - filled, 0)
        };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            anyhow::ensure!(e.kind() == std::io::ErrorKind::Interrupted, e);
            continue;
        }
        filled += n as usize;
    }
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    linuxpilot_shared::secret::zeroize_bytes(&mut bytes);
    Ok(token)
}

#[derive(Debug, Clone)]
pub struct AdminGrant {
    pub username: String,
    pub uid: u32,
    expires: Instant,
}
#[derive(Default)]
pub struct AdminSessions {
    grants: HashMap<linuxpilot_shared::secret::SecretString, AdminGrant>,
}
impl AdminSessions {
    fn purge(&mut self) {
        let now = Instant::now();
        self.grants.retain(|_, g| g.expires > now);
    }
    pub fn issue(&mut self, username: &str, uid: u32) -> anyhow::Result<String> {
        self.purge();
        if self.grants.len() >= MAX_GRANTS
            && let Some(oldest) = self
                .grants
                .iter()
                .min_by_key(|(_, g)| g.expires)
                .map(|(t, _)| t.clone())
        {
            self.grants.remove(&oldest);
        }
        let token = random_token()?;
        self.grants.insert(
            linuxpilot_shared::secret::SecretString::new(token.clone()),
            AdminGrant {
                username: username.into(),
                uid,
                expires: Instant::now() + ADMIN_LIFETIME,
            },
        );
        Ok(token)
    }
    pub fn get(&mut self, token: &str) -> Option<AdminGrant> {
        self.purge();
        let key = linuxpilot_shared::secret::SecretString::from(token);
        self.grants.get(&key).cloned()
    }
    pub fn revoke(&mut self, token: &str) {
        let key = linuxpilot_shared::secret::SecretString::from(token);
        self.grants.remove(&key);
    }
    /// Called when an account loses administrator rights or no longer resolves.
    pub fn revoke_user(&mut self, username: &str) {
        self.grants.retain(|_, g| g.username != username);
    }
    /// Revoke and zeroize every in-memory administrator session on shutdown.
    pub fn revoke_all(&mut self) {
        self.grants.clear();
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.grants.len()
    }
}

/// Per-account limit on failed authentications, independent of the API's
/// per-address rate limit: a distributed guesser still hits this ceiling.
#[derive(Default)]
pub struct Throttle {
    failures: HashMap<String, (Instant, u32)>,
}
impl Throttle {
    pub fn allowed(&mut self, username: &str) -> bool {
        match self.failures.get(username) {
            Some((since, count)) if since.elapsed() < FAILURE_WINDOW => *count < MAX_FAILURES,
            Some(_) => {
                self.failures.remove(username);
                true
            }
            None => true,
        }
    }
    pub fn failed(&mut self, username: &str) {
        if self.failures.len() >= MAX_TRACKED_NAMES {
            self.failures
                .retain(|_, (since, _)| since.elapsed() < FAILURE_WINDOW);
        }
        if self.failures.len() >= MAX_TRACKED_NAMES && !self.failures.contains_key(username) {
            return;
        }
        let entry = self
            .failures
            .entry(username.into())
            .or_insert((Instant::now(), 0));
        if entry.0.elapsed() >= FAILURE_WINDOW {
            *entry = (Instant::now(), 0);
        }
        entry.1 += 1;
    }
    pub fn succeeded(&mut self, username: &str) {
        self.failures.remove(username);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_are_random_scoped_and_revocable() {
        let mut s = AdminSessions::default();
        let a = s.issue("alice", 1000).unwrap();
        let b = s.issue("bob", 1001).unwrap();
        assert_ne!(a, b);
        assert!(linuxpilot_shared::valid_admin_token(&a));
        assert_eq!(s.get(&a).unwrap().username, "alice");
        assert!(s.get(&"0".repeat(64)).is_none());
        s.revoke(&a);
        assert!(s.get(&a).is_none());
        s.issue("bob", 1001).unwrap();
        s.revoke_user("bob");
        assert_eq!(s.len(), 0);
    }
    #[test]
    fn grant_table_is_bounded() {
        let mut s = AdminSessions::default();
        for _ in 0..MAX_GRANTS + 5 {
            s.issue("alice", 1000).unwrap();
        }
        assert_eq!(s.len(), MAX_GRANTS);
    }
    #[test]
    fn throttle_blocks_after_repeated_failures_and_resets_on_success() {
        let mut t = Throttle::default();
        for _ in 0..MAX_FAILURES {
            assert!(t.allowed("alice"));
            t.failed("alice");
        }
        assert!(!t.allowed("alice"));
        assert!(t.allowed("bob"));
        t.succeeded("alice");
        assert!(t.allowed("alice"));
    }
}
