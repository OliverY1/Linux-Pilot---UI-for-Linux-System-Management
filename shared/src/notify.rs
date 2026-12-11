//! Minimal `sd_notify(3)` helper for systemd `Type=notify` services without
//! external dependencies.
use std::{
    ffi::OsStr,
    os::unix::{ffi::OsStrExt, net::UnixDatagram},
    path::Path,
};

/// Send a notification payload (such as `"READY=1"` or `"STOPPING=1"`) to the
/// systemd notify socket named by `$NOTIFY_SOCKET`. Returns `Ok(true)` if a
/// datagram was sent, `Ok(false)` if `$NOTIFY_SOCKET` is unset or empty.
pub fn sd_notify(state: &str) -> std::io::Result<bool> {
    let Some(raw) = std::env::var_os("NOTIFY_SOCKET") else {
        return Ok(false);
    };
    send_to_socket(&raw, state)
}

pub fn send_to_socket(socket_name: &OsStr, state: &str) -> std::io::Result<bool> {
    let bytes = socket_name.as_bytes();
    if bytes.is_empty() {
        return Ok(false);
    }
    let sock = UnixDatagram::unbound()?;
    if bytes[0] == b'/' {
        sock.send_to(state.as_bytes(), Path::new(socket_name))?;
        Ok(true)
    } else if bytes[0] == b'@' {
        #[cfg(target_os = "linux")]
        {
            use std::os::linux::net::SocketAddrExt;
            let addr = std::os::unix::net::SocketAddr::from_abstract_name(&bytes[1..])?;
            sock.send_to_addr(state.as_bytes(), &addr)?;
            Ok(true)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(false)
        }
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_datagrams_to_filesystem_notify_socket() {
        let dir = std::env::temp_dir().join(format!("lp-sdnotify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock_path = dir.join("notify.sock");
        let receiver = UnixDatagram::bind(&sock_path).unwrap();
        receiver
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();

        assert!(send_to_socket(sock_path.as_os_str(), "READY=1").unwrap());
        let mut buf = [0u8; 64];
        let n = receiver.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"READY=1");

        assert!(send_to_socket(sock_path.as_os_str(), "STOPPING=1").unwrap());
        let n = receiver.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"STOPPING=1");

        assert!(!send_to_socket(OsStr::new(""), "READY=1").unwrap());
        assert!(!send_to_socket(OsStr::new("relative.sock"), "READY=1").unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
