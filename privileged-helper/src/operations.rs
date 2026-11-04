use crate::authorization::Policy;
use linuxpilot_shared::{Operation, ProcessSignal, ServiceAction, valid_name, valid_service};
use std::{
    io::Read,
    os::fd::{AsRawFd, FromRawFd},
    process::Stdio,
};
use tokio::{io::AsyncWriteExt, process::Command};
fn check_name(n: &str) -> anyhow::Result<()> {
    anyhow::ensure!(valid_name(n), "Invalid account or group name");
    Ok(())
}
fn regular_user(n: &str) -> anyhow::Result<()> {
    check_name(n)?;
    let p = std::fs::read_to_string("/etc/passwd")?;
    let uid = p.lines().find_map(|l| {
        let f: Vec<_> = l.split(':').collect();
        if f.len() == 7 && f[0] == n {
            f[2].parse::<u32>().ok()
        } else {
            None
        }
    });
    anyhow::ensure!(
        uid.is_some_and(|v| (1000..65534).contains(&v)),
        "Only existing regular users may be changed"
    );
    anyhow::ensure!(n != "linuxpilot", "The service account is protected");
    // Resetting a sudoer password or modifying a privileged account would defeat
    // the regular-account boundary. Fail closed for known privileged memberships.
    let groups = std::fs::read_to_string("/etc/group")?;
    let primary = p.lines().find_map(|l| {
        let f: Vec<_> = l.split(':').collect();
        if f.len() == 7 && f[0] == n {
            f[3].parse::<u32>().ok()
        } else {
            None
        }
    });
    for line in groups.lines() {
        let f: Vec<_> = line.split(':').collect();
        if f.len() == 4
            && [
                "root",
                "sudo",
                "wheel",
                "docker",
                "lxd",
                "incus-admin",
                "adm",
                "shadow",
                "disk",
                "systemd-journal",
            ]
            .contains(&f[0])
        {
            let gid = f[2].parse::<u32>().ok();
            anyhow::ensure!(
                !(gid.is_some() && gid == primary) && !f[3].split(',').any(|u| u == n),
                "Privileged user accounts are protected"
            );
        }
    }
    Ok(())
}
fn regular_group(n: &str) -> anyhow::Result<()> {
    check_name(n)?;
    anyhow::ensure!(
        ![
            "root",
            "sudo",
            "wheel",
            "docker",
            "lxd",
            "incus-admin",
            "adm",
            "shadow",
            "disk",
            "systemd-journal",
            "linuxpilot"
        ]
        .contains(&n),
        "Privileged groups are protected"
    );
    let p = std::fs::read_to_string("/etc/group")?;
    let gid = p.lines().find_map(|l| {
        let f: Vec<_> = l.split(':').collect();
        if f.len() == 4 && f[0] == n {
            f[2].parse::<u32>().ok()
        } else {
            None
        }
    });
    anyhow::ensure!(
        gid.is_some_and(|v| (1000..65534).contains(&v)),
        "Only regular groups may be changed"
    );
    Ok(())
}
pub fn validate(op: &Operation, policy: &Policy) -> anyhow::Result<()> {
    op.validate_input().map_err(|e| anyhow::anyhow!(e))?;
    match op {
        Operation::CreateUser { username } => {
            check_name(username)?;
            anyhow::ensure!(username != "linuxpilot", "Service account is protected");
        }
        Operation::LockUser { username, .. } => regular_user(username)?,
        Operation::SetPassword { username, password } => {
            regular_user(username)?;
            anyhow::ensure!(
                password.len() >= 12
                    && password.len() <= 256
                    && !password.contains(['\n', '\r', '\0']),
                "Invalid password"
            );
        }
        Operation::CreateGroup { name } => {
            check_name(name)?;
            anyhow::ensure!(
                !["sudo", "wheel", "docker", "lxd", "linuxpilot"].contains(&name.as_str()),
                "Protected group"
            );
        }
        Operation::GroupMember {
            group, username, ..
        } => {
            regular_user(username)?;
            regular_group(group)?;
        }
        Operation::Service { name, .. } => {
            anyhow::ensure!(
                valid_service(name) && policy.services.contains(name),
                "Service is not in the root-owned allowlist"
            );
            anyhow::ensure!(
                !name.starts_with("linuxpilot")
                    && !["dbus.service", "systemd-logind.service"].contains(&name.as_str()),
                "Critical service is protected"
            );
        }
        Operation::Signal { pid, .. } => {
            anyhow::ensure!(
                *pid > 1 && *pid != std::process::id(),
                "Critical process is protected"
            );
        }
        Operation::Chmod { path, mode } => {
            anyhow::ensure!(
                !path.is_empty()
                    && path.len() <= 4096
                    && std::path::Path::new(path)
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                "Use a relative file path without traversal"
            );
            anyhow::ensure!(
                *mode <= 0o777 && mode & 0o002 == 0,
                "setuid, setgid, special and world-writable modes are prohibited"
            );
        }
    }
    Ok(())
}
/// Construct a command specification separately so tests never run host mutations.
pub fn command_spec(op: &Operation) -> Option<(&'static str, Vec<String>)> {
    match op {
        Operation::CreateUser { username } => Some((
            "/usr/sbin/useradd",
            vec![
                "--create-home".into(),
                "--shell".into(),
                "/usr/sbin/nologin".into(),
                "--".into(),
                username.clone(),
            ],
        )),
        Operation::LockUser { username, locked } => Some((
            "/usr/sbin/usermod",
            vec![
                if *locked { "--lock" } else { "--unlock" }.into(),
                "--".into(),
                username.clone(),
            ],
        )),
        Operation::SetPassword { .. } => Some(("/usr/sbin/chpasswd", vec![])),
        Operation::CreateGroup { name } => {
            Some(("/usr/sbin/groupadd", vec!["--".into(), name.clone()]))
        }
        Operation::GroupMember {
            group,
            username,
            add,
        } => Some((
            "/usr/bin/gpasswd",
            vec![
                if *add { "--add" } else { "--delete" }.into(),
                username.clone(),
                group.clone(),
            ],
        )),
        Operation::Service { name, action } => Some((
            "/usr/bin/systemctl",
            vec![
                "--no-ask-password".into(),
                match action {
                    ServiceAction::Start => "start",
                    ServiceAction::Stop => "stop",
                    ServiceAction::Restart => "restart",
                    ServiceAction::Reload => "reload",
                    ServiceAction::Enable => "enable",
                    ServiceAction::Disable => "disable",
                }
                .into(),
                "--".into(),
                name.clone(),
            ],
        )),
        _ => None,
    }
}
pub async fn execute(op: Operation, policy: &Policy) -> anyhow::Result<()> {
    validate(&op, policy)?;
    match &op {
        Operation::Chmod { path, mode } => {
            let dir = cap_std::fs::Dir::open_ambient_dir(
                &policy.file_root,
                cap_std::ambient_authority(),
            )?;
            use cap_std::fs::OpenOptionsExt;
            let file = dir.open_with(
                path,
                cap_std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW),
            )?;
            let m = file.metadata()?;
            use cap_std::fs::{MetadataExt, PermissionsExt};
            anyhow::ensure!(
                m.is_file() && m.nlink() == 1,
                "Only regular files with one link can be changed"
            );
            // The root-owned policy root must exclude the API database and configuration.
            file.set_permissions(cap_std::fs::Permissions::from_mode(*mode))?;
            return Ok(());
        }
        Operation::Signal {
            pid,
            start_time,
            signal,
        } => {
            // Pin the process identity before validating /proc to close PID reuse races.
            let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, *pid, 0) } as i32;
            anyhow::ensure!(fd >= 0, "pidfd_open unavailable or process missing");
            let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
            let status = std::fs::read_to_string(format!("/proc/{pid}/status"))?;
            let uid = status.lines().find_map(|l| {
                l.strip_prefix("Uid:")
                    .and_then(|v| v.split_whitespace().next())
                    .and_then(|v| v.parse::<u32>().ok())
            });
            anyhow::ensure!(
                uid.is_some_and(|u| (1000..65534).contains(&u) && u != policy.api_uid),
                "Only regular user processes can receive signals"
            );
            let mut stat = String::new();
            std::fs::File::open(format!("/proc/{pid}/stat"))?.read_to_string(&mut stat)?;
            let fields = stat
                .rsplit_once(')')
                .ok_or_else(|| anyhow::anyhow!("Invalid process stat"))?
                .1
                .split_whitespace()
                .collect::<Vec<_>>();
            let ticks = fields
                .get(19)
                .ok_or_else(|| anyhow::anyhow!("Missing process identity"))?
                .parse::<u64>()?;
            let boot = std::fs::read_to_string("/proc/stat")?
                .lines()
                .find_map(|l| l.strip_prefix("btime ").and_then(|v| v.parse::<u64>().ok()))
                .ok_or_else(|| anyhow::anyhow!("Boot time unavailable"))?;
            let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
            anyhow::ensure!(hz > 0, "Clock unavailable");
            anyhow::ensure!(
                boot + ticks / hz as u64 == *start_time,
                "Process identity changed; refresh the process list"
            );
            let sig = match signal {
                ProcessSignal::Terminate => libc::SIGTERM,
                ProcessSignal::Kill => libc::SIGKILL,
                ProcessSignal::Hangup => libc::SIGHUP,
            };
            // Sending as the target's unprivileged uid makes the kernel recheck
            // credentials at delivery time, even if it execs a setuid program.
            let raw_fd = fd.as_raw_fd();
            let mut worker = Command::new(std::env::current_exe()?);
            worker
                .args(["--signal-worker", &raw_fd.to_string(), &sig.to_string()])
                .uid(uid.unwrap())
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            use std::os::unix::process::CommandExt;
            unsafe {
                worker.as_std_mut().pre_exec(move || {
                    if libc::fcntl(raw_fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let status =
                tokio::time::timeout(std::time::Duration::from_secs(5), worker.status()).await??;
            anyhow::ensure!(
                status.success(),
                "The kernel rejected the signal under the target uid"
            );
            return Ok(());
        }
        _ => {}
    }
    let (path, args) = command_spec(&op).ok_or_else(|| anyhow::anyhow!("Unsupported operation"))?;
    let mut child = Command::new(path)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(if matches!(op, Operation::SetPassword { .. }) {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    if let Operation::SetPassword { username, password } = op {
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(format!("{username}:{password}\n").as_bytes())
            .await?;
        drop(stdin);
    }
    let status = tokio::time::timeout(std::time::Duration::from_secs(25), child.wait()).await??;
    anyhow::ensure!(
        status.success(),
        "OS command failed; consult the system journal"
    );
    Ok(())
}
/// Used only by a child after setuid. A caller can never gain signal authority
/// through this mode: pidfd_send_signal always applies that caller's OS creds.
pub fn signal_worker(args: &[String]) -> Option<anyhow::Result<()>> {
    if args.get(1).map(String::as_str) != Some("--signal-worker") {
        return None;
    }
    Some((|| {
        anyhow::ensure!(
            args.len() == 4 && unsafe { libc::geteuid() } != 0,
            "Invalid unprivileged signal worker"
        );
        let fd = args[2].parse::<i32>()?;
        let sig = args[3].parse::<i32>()?;
        anyhow::ensure!(
            fd >= 3 && [libc::SIGTERM, libc::SIGKILL, libc::SIGHUP].contains(&sig),
            "Invalid signal worker arguments"
        );
        anyhow::ensure!(
            unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd,
                    sig,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            } == 0,
            "Signal denied"
        );
        Ok(())
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> Policy {
        Policy {
            api_uid: 991,
            file_root: "/srv/files".into(),
            grants: vec![],
            services: vec!["nginx.service".into()],
        }
    }
    #[test]
    fn validates_without_executing() {
        for op in [
            Operation::CreateUser {
                username: "x;id".into(),
            },
            Operation::Service {
                name: "ssh.service".into(),
                action: ServiceAction::Stop,
            },
            Operation::Chmod {
                path: "../etc/shadow".into(),
                mode: 0o644,
            },
            Operation::Chmod {
                path: "x".into(),
                mode: 0o4777,
            },
            Operation::Signal {
                pid: 1,
                start_time: 0,
                signal: ProcessSignal::Kill,
            },
        ] {
            assert!(validate(&op, &policy()).is_err());
        }
    }
    #[test]
    fn command_has_separate_arguments() {
        let op = Operation::CreateUser {
            username: "alice".into(),
        };
        assert!(validate(&op, &policy()).is_ok());
        let (path, args) = command_spec(&op).unwrap();
        assert_eq!(path, "/usr/sbin/useradd");
        assert_eq!(&args[args.len() - 2..], &["--", "alice"]);
    }
    #[test]
    fn password_never_in_argv() {
        let op = Operation::SetPassword {
            username: "alice".into(),
            password: "secret-value".into(),
        };
        assert!(command_spec(&op).unwrap().1.is_empty());
    }
    #[tokio::test]
    async fn chmod_is_confined_and_rejects_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let target = root.join("document");
        std::fs::write(&target, "fixture").unwrap();
        let mut p = policy();
        p.file_root = root.clone();
        execute(
            Operation::Chmod {
                path: "document".into(),
                mode: 0o640,
            },
            &p,
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
        symlink("document", root.join("link")).unwrap();
        assert!(
            execute(
                Operation::Chmod {
                    path: "link".into(),
                    mode: 0o600
                },
                &p
            )
            .await
            .is_err()
        );
        std::fs::hard_link(&target, temp.path().join("hardlink")).unwrap();
        assert!(
            execute(
                Operation::Chmod {
                    path: "document".into(),
                    mode: 0o600
                },
                &p
            )
            .await
            .is_err()
        );
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
    #[test]
    fn signal_worker_only_controls_an_owned_fixture_process() {
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let mut child = std::process::Command::new("/usr/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id(), 0) } as i32;
        if raw < 0 {
            let _ = child.kill();
            let _ = child.wait();
            panic!("pidfd is required for this adapter");
        }
        let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(raw) };
        let args = vec![
            "helper".into(),
            "--signal-worker".into(),
            fd.as_raw_fd().to_string(),
            libc::SIGTERM.to_string(),
        ];
        let result = signal_worker(&args).unwrap();
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().unwrap();
        result.unwrap();
        assert!(!status.success());
    }
}
