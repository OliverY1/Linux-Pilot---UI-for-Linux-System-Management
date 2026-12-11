//! Restricted POSIX PTY terminal engine running strictly as the signed-in
//! non-root Linux administrator account (never root).
//!
//! Uses Linux POSIX PTY syscalls (`posix_openpt`, `grantpt`, `unlockpt`,
//! `ptsname_r`, `setsid`, `TIOCSCTTY`, `TIOCSWINSZ`) directly through `libc`
//! and non-blocking `tokio::io::unix::AsyncFd` I/O — zero external PTY crates.
use crate::{authorization::Policy, nss};
use linuxpilot_shared::{HelperResponse, base64_decode, base64_encode, codes};
use serde::Deserialize;
use serde_json::json;
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, unix::AsyncFd},
    net::UnixStream,
    process::Command,
};

pub const MAX_TERMINAL_SESSIONS: usize = 4;
const MAX_INPUT_FRAME_BYTES: usize = 16 * 1024;
const MAX_LINE_BYTES: usize = 32 * 1024;
const PTY_READ_CHUNK: usize = 4096;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientFrame {
    Input { data_b64: String },
    Resize { cols: u16, rows: u16 },
}

pub fn clamp_window_size(cols: u16, rows: u16) -> (u16, u16) {
    (cols.clamp(20, 300), rows.clamp(5, 120))
}

pub fn parse_client_frame(line: &str) -> Option<ClientFrame> {
    if line.len() > MAX_LINE_BYTES {
        return None;
    }
    serde_json::from_str::<ClientFrame>(line.trim()).ok()
}

fn set_window_size(fd: RawFd, cols: u16, rows: u16) -> io::Result<()> {
    let (cols, rows) = clamp_window_size(cols, rows);
    let ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: `ws` is a valid initialized `libc::winsize` struct.
    if unsafe { libc::ioctl(fd, libc::TIOCSWINSZ as _, &ws) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn open_pty_pair(cols: u16, rows: u16) -> io::Result<(OwnedFd, OwnedFd)> {
    // SAFETY: standard POSIX PTY creation sequence on Linux.
    unsafe {
        let master_raw = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        if master_raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let master = OwnedFd::from_raw_fd(master_raw);
        if libc::grantpt(master.as_raw_fd()) != 0 {
            return Err(io::Error::last_os_error());
        }
        if libc::unlockpt(master.as_raw_fd()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut name_buf = [0 as libc::c_char; 256];
        if libc::ptsname_r(master.as_raw_fd(), name_buf.as_mut_ptr(), name_buf.len()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let slave_raw = libc::open(
            name_buf.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        );
        if slave_raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let slave = OwnedFd::from_raw_fd(slave_raw);
        set_window_size(master.as_raw_fd(), cols, rows)?;
        Ok((master, slave))
    }
}

fn set_nonblocking(fd: RawFd) -> io::Result<()> {
    // SAFETY: standard fcntl non-blocking setup on an open PTY master descriptor.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 {
            return Err(io::Error::last_os_error());
        }
        if libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn lookup_user_groups(username: &str, gid: u32) -> Vec<u32> {
    let Ok(c_name) = CString::new(username) else {
        return vec![gid];
    };
    let mut ngroups: libc::c_int = 64;
    let mut groups = vec![0 as libc::gid_t; ngroups as usize];
    // SAFETY: `groups` holds at least `ngroups` elements.
    let rc = unsafe {
        libc::getgrouplist(
            c_name.as_ptr(),
            gid as libc::gid_t,
            groups.as_mut_ptr(),
            &mut ngroups,
        )
    };
    if rc < 0 && ngroups > 0 && ngroups <= 256 {
        groups.resize(ngroups as usize, 0);
        let rc2 = unsafe {
            libc::getgrouplist(
                c_name.as_ptr(),
                gid as libc::gid_t,
                groups.as_mut_ptr(),
                &mut ngroups,
            )
        };
        if rc2 < 0 {
            return vec![gid];
        }
    } else if rc < 0 {
        return vec![gid];
    }
    groups.truncate(ngroups.max(0) as usize);
    if groups.is_empty() {
        groups.push(gid as libc::gid_t);
    }
    groups
}

async fn write_json_line(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    value: &serde_json::Value,
) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).await
}

async fn write_response_and_close(mut stream: UnixStream, resp: HelperResponse) {
    if let Ok(mut bytes) = serde_json::to_vec(&resp) {
        bytes.push(b'\n');
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.write_all(&bytes)).await;
    }
}

fn denied(code: &str, message: impl Into<String>) -> HelperResponse {
    HelperResponse {
        ok: false,
        code: code.into(),
        message: message.into(),
        data: None,
    }
}

fn validate_shell_and_home(account: &nss::Account, allow_root: bool) -> Result<(), &'static str> {
    let is_root = account.uid == 0 && account.name == "root";
    if is_root {
        if !allow_root {
            return Err(
                "Root browser terminal is disabled in /etc/linuxpilot/helper.toml (set allow_root_terminal = true to opt in)",
            );
        }
    } else if !nss::REGULAR_UIDS.contains(&account.uid) || account.gid == 0 {
        return Err("Terminal access is only permitted for regular non-root Linux accounts");
    }
    if account.shell.is_empty()
        || !account.shell.starts_with('/')
        || !nss::login_shell_allowed(&account.shell)
        || !Path::new(&account.shell).is_file()
    {
        return Err("Account does not have an executable login shell");
    }
    if account.home.is_empty()
        || !account.home.starts_with('/')
        || account.home == "/"
        || (!is_root && account.home == "/root")
        || !Path::new(&account.home).is_dir()
    {
        return Err("Account does not have a valid home directory");
    }
    Ok(())
}

async fn write_pty_all(master: &AsyncFd<OwnedFd>, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        let mut guard = master.writable().await?;
        match guard.try_io(|inner| {
            let fd = inner.get_ref().as_raw_fd();
            // SAFETY: `data` is a valid byte slice for the duration of this write.
            let n = unsafe { libc::write(fd, data.as_ptr().cast(), data.len()) };
            if n < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        }) {
            Ok(Ok(0)) => return Err(io::Error::new(io::ErrorKind::WriteZero, "PTY write zero")),
            Ok(Ok(n)) => data = &data[n..],
            Ok(Err(e)) => return Err(e),
            Err(_would_block) => continue,
        }
    }
    Ok(())
}

fn try_read_pty(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    // SAFETY: `buf` is valid writable memory of `buf.len()` bytes.
    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    if n < 0 {
        let err = io::Error::last_os_error();
        // Linux returns EIO from a PTY master once all slave descriptors close.
        if err.raw_os_error() == Some(libc::EIO) {
            return Ok(0);
        }
        Err(err)
    } else {
        Ok(n as usize)
    }
}

/// Upgrade an authenticated helper IPC socket into a framed interactive PTY bridge.
pub async fn serve(
    stream: UnixStream,
    policy: &Policy,
    state: &crate::State,
    token: &str,
    cols: u16,
    rows: u16,
) {
    if !policy.terminal_enabled {
        write_response_and_close(
            stream,
            denied(
                codes::OPERATION_REJECTED,
                "Browser terminal is disabled in /etc/linuxpilot/helper.toml (terminal_enabled = false)",
            ),
        )
        .await;
        return;
    }

    let (username, expected_uid) = match crate::administrator(policy, state, token) {
        Ok(v) => v,
        Err(resp) => {
            write_response_and_close(stream, resp).await;
            return;
        }
    };

    let Ok(_slot) = state.terminals.clone().try_acquire_owned() else {
        write_response_and_close(
            stream,
            denied(
                codes::OPERATION_REJECTED,
                "Maximum concurrent terminal sessions reached (4)",
            ),
        )
        .await;
        return;
    };

    let account = match nss::user_by_name(&username) {
        Ok(Some(acc)) if acc.uid == expected_uid => acc,
        _ => {
            write_response_and_close(
                stream,
                denied(codes::ADMIN_SESSION_INVALID, "Account lookup failed"),
            )
            .await;
            return;
        }
    };
    if let Err(msg) = validate_shell_and_home(
        &account,
        policy.allow_root_login && policy.allow_root_terminal,
    ) {
        write_response_and_close(stream, denied(codes::OPERATION_REJECTED, msg)).await;
        return;
    }

    let (cols, rows) = clamp_window_size(cols, rows);
    let (master_fd, slave_fd) = match open_pty_pair(cols, rows) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::error!(error = %e, "failed to allocate PTY");
            write_response_and_close(
                stream,
                denied(codes::OPERATION_REJECTED, "Failed to allocate terminal PTY"),
            )
            .await;
            return;
        }
    };

    // Assign slave PTY ownership to the signed-in user before dropping privileges.
    unsafe {
        if libc::fchown(slave_fd.as_raw_fd(), account.uid, account.gid) != 0
            || libc::fchmod(slave_fd.as_raw_fd(), 0o600) != 0
        {
            write_response_and_close(
                stream,
                denied(
                    codes::OPERATION_REJECTED,
                    "Failed to assign terminal ownership",
                ),
            )
            .await;
            return;
        }
    }

    let groups = lookup_user_groups(&account.name, account.gid);
    let uid = account.uid;
    let gid = account.gid;
    let slave_raw = slave_fd.as_raw_fd();
    let master_raw = master_fd.as_raw_fd();

    let term_path = if uid == 0 {
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
    } else {
        "/usr/local/bin:/usr/bin:/bin"
    };
    let mut cmd = Command::new(&account.shell);
    cmd.arg("-l")
        .current_dir(&account.home)
        .env_clear()
        .env("TERM", "xterm-256color")
        .env("HOME", &account.home)
        .env("USER", &account.name)
        .env("LOGNAME", &account.name)
        .env("SHELL", &account.shell)
        .env("PATH", term_path)
        .env("LANG", "C.UTF-8")
        .kill_on_drop(true);

    {
        use std::os::unix::process::CommandExt;
        // SAFETY: runs in the single-threaded forked child immediately before `execve`,
        // allocating no heap memory and calling only async-signal-safe syscalls.
        unsafe {
            cmd.as_std_mut().pre_exec(move || {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(slave_raw, libc::TIOCSCTTY as _, 0) != 0 {
                    return Err(io::Error::last_os_error());
                }
                for target_fd in [0, 1, 2] {
                    if slave_raw == target_fd {
                        if libc::fcntl(target_fd, libc::F_SETFD, 0) < 0 {
                            return Err(io::Error::last_os_error());
                        }
                    } else if libc::dup2(slave_raw, target_fd) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                if slave_raw > 2 {
                    libc::close(slave_raw);
                }
                if master_raw > 2 {
                    libc::close(master_raw);
                }
                if libc::setgroups(groups.len(), groups.as_ptr()) != 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::setgid(gid) != 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::setuid(uid) != 0 {
                    return Err(io::Error::last_os_error());
                }
                libc::umask(0o022);
                Ok(())
            });
        }
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(user = %account.name, error = %e, "terminal shell spawn failed");
            write_response_and_close(
                stream,
                denied(
                    codes::OPERATION_REJECTED,
                    "Failed to start login shell for user",
                ),
            )
            .await;
            return;
        }
    };
    // Close parent's copy of the slave descriptor so EOF propagates cleanly on shell exit.
    drop(slave_fd);

    if let Err(e) = set_nonblocking(master_fd.as_raw_fd()) {
        tracing::error!(error = %e, "failed to configure non-blocking PTY");
        let _ = child.kill().await;
        write_response_and_close(
            stream,
            denied(
                codes::OPERATION_REJECTED,
                "Failed to configure terminal PTY",
            ),
        )
        .await;
        return;
    }

    // SAFETY: `master_fd` is an exclusively owned, open, non-blocking PTY master `OwnedFd`
    // that stays open and unchanged for the entire lifetime of `AsyncFd`.
    let master_async = match unsafe { AsyncFd::register(master_fd) } {
        Ok(fd) => fd,
        Err(e) => {
            tracing::error!(error = %e, "failed to register PTY with Tokio");
            let _ = child.kill().await;
            write_response_and_close(
                stream,
                denied(
                    codes::OPERATION_REJECTED,
                    "Failed to initialize terminal I/O",
                ),
            )
            .await;
            return;
        }
    };

    let idle_seconds = policy.terminal_idle_seconds;
    let ready = HelperResponse {
        ok: true,
        code: "terminal_ready".into(),
        message: "Terminal session started".into(),
        data: Some(json!({
            "username": account.name,
            "shell": account.shell,
            "idle_seconds": idle_seconds,
        })),
    };

    let (read_half, mut write_half) = stream.into_split();
    if let Ok(mut bytes) = serde_json::to_vec(&ready) {
        bytes.push(b'\n');
        if write_half.write_all(&bytes).await.is_err() {
            let _ = child.kill().await;
            return;
        }
    }

    tracing::info!(user = %account.name, uid = account.uid, "terminal session started");

    let mut lines = BufReader::new(read_half).lines();
    let idle_duration = Duration::from_secs(idle_seconds);
    let idle_sleep = tokio::time::sleep(idle_duration);
    tokio::pin!(idle_sleep);

    let mut read_buf = [0u8; PTY_READ_CHUNK];
    let mut exit_reason = "exited";
    let mut exit_code: i32 = 0;

    loop {
        tokio::select! {
            _ = &mut idle_sleep => {
                exit_reason = "idle_timeout";
                break;
            }
            ready_read = master_async.readable() => {
                let Ok(mut guard) = ready_read else { break };
                let read_res = guard.try_io(|inner| try_read_pty(inner.get_ref().as_raw_fd(), &mut read_buf));
                match read_res {
                    Ok(Ok(0)) => break,
                    Ok(Ok(n)) => {
                        idle_sleep.as_mut().reset(tokio::time::Instant::now() + idle_duration);
                        let frame = json!({
                            "type": "output",
                            "data_b64": base64_encode(&read_buf[..n]),
                        });
                        if write_json_line(&mut write_half, &frame).await.is_err() {
                            break;
                        }
                    }
                    Ok(Err(_)) => break,
                    Err(_would_block) => continue,
                }
            }
            incoming = lines.next_line() => {
                match incoming {
                    Ok(Some(line)) => {
                        let Some(frame) = parse_client_frame(&line) else {
                            continue;
                        };
                        idle_sleep.as_mut().reset(tokio::time::Instant::now() + idle_duration);
                        match frame {
                            ClientFrame::Input { data_b64 } => {
                                if let Some(bytes) = base64_decode(&data_b64)
                                    && bytes.len() <= MAX_INPUT_FRAME_BYTES
                                    && write_pty_all(&master_async, &bytes).await.is_err()
                                {
                                    break;
                                }
                            }
                            ClientFrame::Resize { cols, rows } => {
                                let _ = set_window_size(master_async.get_ref().as_raw_fd(), cols, rows);
                            }
                        }
                    }
                    _ => break,
                }
            }
            status = child.wait() => {
                if let Ok(st) = status {
                    exit_code = st.code().unwrap_or(0);
                }
                // Drain any final buffered PTY output before emitting the exit frame.
                for _ in 0..64 {
                    match try_read_pty(master_async.get_ref().as_raw_fd(), &mut read_buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let frame = json!({
                                "type": "output",
                                "data_b64": base64_encode(&read_buf[..n]),
                            });
                            if write_json_line(&mut write_half, &frame).await.is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                break;
            }
        }
    }

    // Terminate the session process group cleanly and reap the child process.
    let child_pid = child.id();
    if let Some(pid) = child_pid {
        // SAFETY: sending SIGHUP to the child session's own process group (started by setsid).
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGHUP);
        }
    }
    let _ = tokio::time::timeout(Duration::from_millis(500), child.wait()).await;
    if let Some(pid) = child_pid {
        // SAFETY: ensure no orphaned subprocesses remain in the session process group.
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
        }
    }
    let _ = child.kill().await;
    if let Ok(Ok(st)) = tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
        exit_code = st.code().unwrap_or(exit_code);
    }

    let _ = write_json_line(
        &mut write_half,
        &json!({ "type": "exit", "code": exit_code, "reason": exit_reason }),
    )
    .await;
    tracing::info!(user = %account.name, reason = exit_reason, code = exit_code, "terminal session closed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_window_dimensions_and_parses_frames() {
        assert_eq!(clamp_window_size(1, 1), (20, 5));
        assert_eq!(clamp_window_size(120, 40), (120, 40));
        assert_eq!(clamp_window_size(999, 999), (300, 120));

        assert_eq!(
            parse_client_frame(r#"{"type":"resize","cols":100,"rows":30}"#),
            Some(ClientFrame::Resize {
                cols: 100,
                rows: 30
            })
        );
        assert_eq!(
            parse_client_frame(r#"{"type":"input","data_b64":"aGkK"}"#),
            Some(ClientFrame::Input {
                data_b64: "aGkK".into()
            })
        );
        assert!(parse_client_frame(r#"{"type":"exec","cmd":"id"}"#).is_none());
    }

    #[test]
    fn rejects_root_or_invalid_shell_and_home_accounts() {
        let root_acc = nss::Account {
            name: "root".into(),
            uid: 0,
            gid: 0,
            home: "/root".into(),
            shell: "/bin/bash".into(),
        };
        assert!(validate_shell_and_home(&root_acc, false).is_err());
        if Path::new("/root").is_dir() && Path::new("/bin/bash").is_file() {
            assert!(validate_shell_and_home(&root_acc, true).is_ok());
        }

        let sys_acc = nss::Account {
            name: "daemon".into(),
            uid: 1,
            gid: 1,
            home: "/usr/sbin".into(),
            shell: "/bin/sh".into(),
        };
        assert!(validate_shell_and_home(&sys_acc, false).is_err());
        assert!(validate_shell_and_home(&sys_acc, true).is_err());

        let bad_shell = nss::Account {
            name: "alice".into(),
            uid: 1000,
            gid: 1000,
            home: "/tmp".into(),
            shell: "/nonexistent/shell".into(),
        };
        assert!(validate_shell_and_home(&bad_shell, false).is_err());

        let nologin = nss::Account {
            name: "alice".into(),
            uid: 1000,
            gid: 1000,
            home: "/tmp".into(),
            shell: "/usr/sbin/nologin".into(),
        };
        assert!(validate_shell_and_home(&nologin, false).is_err());
    }

    #[test]
    fn allocates_and_resizes_posix_pty_pair() {
        let (master, slave) = open_pty_pair(80, 24).unwrap();
        set_window_size(master.as_raw_fd(), 120, 40).unwrap();
        set_nonblocking(master.as_raw_fd()).unwrap();
        drop(slave);
        drop(master);
    }
}
