//! Account lookups through NSS (`getpwnam_r`, `getgrouplist`, `getgrgid_r`),
//! so accounts from LDAP/SSSD resolve the same way as for `login` or `sshd`.
use crate::authorization::Policy;
use linuxpilot_shared::{Identity, valid_name};
use std::ffi::{CStr, CString};
/// Debian's `UID_MIN`/`UID_MAX` for regular accounts (`/etc/login.defs`).
/// 65534 is `nobody`.
pub const REGULAR_UIDS: std::ops::Range<u32> = 1000..65534;
const NON_LOGIN_SHELLS: [&str; 4] = [
    "/usr/sbin/nologin",
    "/sbin/nologin",
    "/bin/false",
    "/usr/bin/false",
];
const MAX_BUFFER: usize = 1 << 20;
#[derive(Debug, Clone)]
pub struct Account {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: String,
    pub shell: String,
}
fn owned(p: *const libc::c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        // SAFETY: NSS returns NUL-terminated strings inside the caller's buffer.
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}
pub fn user_by_name(name: &str) -> anyhow::Result<Option<Account>> {
    anyhow::ensure!(valid_name(name), "Invalid account name");
    let c_name = CString::new(name)?;
    let mut buf = vec![0u8; 4096];
    loop {
        // SAFETY: zeroed passwd is a valid out-parameter; buf outlives every pointer read below.
        let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let rc = unsafe {
            libc::getpwnam_r(
                c_name.as_ptr(),
                &mut pwd,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut result,
            )
        };
        if rc == libc::ERANGE && buf.len() < MAX_BUFFER {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        anyhow::ensure!(
            rc == 0,
            "Account lookup failed: {}",
            std::io::Error::from_raw_os_error(rc)
        );
        if result.is_null() {
            return Ok(None);
        }
        return Ok(Some(Account {
            name: owned(pwd.pw_name),
            uid: pwd.pw_uid,
            gid: pwd.pw_gid,
            home: owned(pwd.pw_dir),
            shell: owned(pwd.pw_shell),
        }));
    }
}
fn group_name(gid: u32) -> anyhow::Result<Option<String>> {
    let mut buf = vec![0u8; 4096];
    loop {
        // SAFETY: as in user_by_name.
        let mut grp: libc::group = unsafe { std::mem::zeroed() };
        let mut result: *mut libc::group = std::ptr::null_mut();
        let rc = unsafe {
            libc::getgrgid_r(
                gid,
                &mut grp,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut result,
            )
        };
        if rc == libc::ERANGE && buf.len() < MAX_BUFFER {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        anyhow::ensure!(
            rc == 0,
            "Group lookup failed: {}",
            std::io::Error::from_raw_os_error(rc)
        );
        return Ok((!result.is_null()).then(|| owned(grp.gr_name)));
    }
}
/// Names of every group the account belongs to, including its primary group.
pub fn group_names(account: &Account) -> anyhow::Result<Vec<String>> {
    let c_name = CString::new(account.name.as_str())?;
    let mut capacity: libc::c_int = 64;
    let gids = loop {
        let mut gids: Vec<libc::gid_t> = vec![0; capacity as usize];
        let mut count = capacity;
        // SAFETY: gids has room for `count` entries; glibc updates count.
        let rc = unsafe {
            libc::getgrouplist(c_name.as_ptr(), account.gid, gids.as_mut_ptr(), &mut count)
        };
        if rc >= 0 {
            gids.truncate(count.max(0) as usize);
            break gids;
        }
        anyhow::ensure!(capacity < 65536, "Too many group memberships");
        capacity = count.max(capacity.saturating_mul(2)).min(65536);
    };
    let mut names = Vec::with_capacity(gids.len());
    for gid in gids {
        if let Some(name) = group_name(gid)?
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    Ok(names)
}
pub fn login_shell_allowed(shell: &str) -> bool {
    if shell.is_empty() || NON_LOGIN_SHELLS.contains(&shell) {
        return false;
    }
    std::fs::read_to_string("/etc/shells")
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .any(|l| !l.starts_with('#') && l == shell)
}
/// Resolve an account that may sign in: a regular uid, a login shell, not the
/// API service account and not disallowed by policy. Anything else is `None`.
pub fn login_identity(policy: &Policy, username: &str) -> anyhow::Result<Option<Identity>> {
    if !valid_name(username) || policy.login_disallowed(username) {
        return Ok(None);
    }
    let Some(account) = user_by_name(username)? else {
        return Ok(None);
    };
    // The installed API runs as a system account, which the UID range already
    // excludes. In a source checkout it runs as the developer, who may sign in.
    // `root` (UID 0) is permitted only when `allow_root_login = true` in policy.
    let is_allowed_root = policy.allow_root_login && account.name == "root" && account.uid == 0;
    if account.name != username
        || (!is_allowed_root && !REGULAR_UIDS.contains(&account.uid))
        || !login_shell_allowed(&account.shell)
    {
        return Ok(None);
    }
    let groups = group_names(&account)?;
    let can_administer = is_allowed_root || groups.iter().any(|g| policy.is_admin_group(g));
    Ok(Some(Identity {
        username: account.name,
        uid: account.uid,
        gid: account.gid,
        groups,
        can_administer,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_the_current_account_through_nss() {
        let uid = unsafe { libc::geteuid() };
        let Ok(name) = std::env::var("USER") else {
            return;
        };
        let Some(account) = user_by_name(&name).ok().flatten() else {
            return;
        };
        assert_eq!(account.uid, uid);
        let groups = group_names(&account).unwrap();
        assert!(!groups.is_empty(), "the primary group is always included");
        assert!(user_by_name("no-such-account-xyz").unwrap().is_none());
    }
    #[test]
    fn root_system_and_nologin_accounts_never_sign_in() {
        let policy = crate::authorization::test_policy(991, "/srv".into());
        assert!(login_identity(&policy, "root").unwrap().is_none());
        assert!(login_identity(&policy, "daemon").unwrap().is_none());
        assert!(login_identity(&policy, "nobody").unwrap().is_none());
        assert!(login_identity(&policy, "Bad;Name").unwrap().is_none());
        assert!(!login_shell_allowed("/usr/sbin/nologin"));
        assert!(!login_shell_allowed(""));

        let mut root_policy = crate::authorization::test_policy(991, "/srv".into());
        root_policy.allow_root_login = true;
        let root_id = login_identity(&root_policy, "root").unwrap().unwrap();
        assert_eq!(root_id.username, "root");
        assert_eq!(root_id.uid, 0);
        assert!(root_id.can_administer);
        // Non-root system accounts remain strictly refused even when allow_root_login = true.
        assert!(login_identity(&root_policy, "daemon").unwrap().is_none());
        assert!(login_identity(&root_policy, "nobody").unwrap().is_none());
    }
}
