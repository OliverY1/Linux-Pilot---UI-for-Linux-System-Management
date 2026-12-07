mod authorization;
mod operations;
use linuxpilot_shared::{HelperRequest, HelperResponse};
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::Path,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
pub async fn handle_connection(
    mut stream: tokio::net::UnixStream,
    policy: &authorization::Policy,
) -> anyhow::Result<()> {
    let peer = stream.peer_cred()?;
    if peer.uid() != policy.api_uid {
        tracing::warn!(uid = peer.uid(), "IPC peer denied");
        return Ok(());
    }
    let mut line = String::new();
    let read = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        BufReader::new(&mut stream).take(16385).read_line(&mut line),
    )
    .await;
    if !matches!(read, Ok(Ok(n)) if n > 0 && n <= 16384) || !line.ends_with('\n') {
        return Ok(());
    }
    let request: HelperRequest = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(_) => {
            return Ok(());
        }
    };
    let permission = request.operation.permission();
    let target = request.operation.target();
    let response = if !policy.authorize(peer.uid(), &request.actor, permission) {
        HelperResponse {
            ok: false,
            code: "os_grant_required".into(),
            message:
                "The OS administrator has not granted this operation to this application account"
                    .into(),
            data: None,
        }
    } else {
        match operations::execute(request.operation, policy).await {
            Ok(data) => HelperResponse {
                ok: true,
                code: "completed".into(),
                message: "Operation completed".into(),
                data,
            },
            Err(e) => {
                tracing::warn!(error = %e, "privileged operation rejected");
                HelperResponse {
                    ok: false,
                    code: "operation_rejected".into(),
                    message: e.to_string(),
                    data: None,
                }
            }
        }
    };
    tracing::info!(
        actor = %request.actor,
        operation = permission,
        target = %target,
        ok = response.ok,
        "privileged operation"
    );
    let mut response = serde_json::to_vec(&response)?;
    response.push(b'\n');
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        stream.write_all(&response),
    )
    .await;
    Ok(())
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if let Some(result) = operations::signal_worker(&std::env::args().collect::<Vec<_>>()) {
        return result;
    }
    anyhow::ensure!(unsafe { libc::geteuid() } == 0, "Helper requires root");
    unsafe {
        libc::umask(0o077);
    }
    tracing_subscriber::fmt()
        .with_env_filter("linuxpilot_helper=info")
        .init();
    let policy_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/etc/linuxpilot/helper.toml".into());
    authorization::Policy::load(Path::new(&policy_path))?;
    let dir = Path::new("/run/linuxpilot");
    std::fs::create_dir_all(dir)?;
    let m = std::fs::symlink_metadata(dir)?;
    anyhow::ensure!(
        m.is_dir() && m.uid() == 0 && m.permissions().mode() & 0o022 == 0,
        "Unsafe socket directory"
    );
    let socket = dir.join("helper.sock");
    if let Ok(m) = std::fs::symlink_metadata(&socket) {
        anyhow::ensure!(
            m.file_type().is_socket() && m.uid() == 0,
            "Unsafe existing socket"
        );
        anyhow::ensure!(
            tokio::net::UnixStream::connect(&socket).await.is_err(),
            "Helper already running"
        );
        std::fs::remove_file(&socket)?;
    }
    let listener = tokio::net::UnixListener::bind(&socket)?;
    // systemd supplies Group=linuxpilot, inherited by this socket.
    unsafe {
        anyhow::ensure!(
            libc::chown(
                std::ffi::CString::new(socket.as_os_str().as_encoded_bytes())?.as_ptr(),
                0,
                libc::getegid()
            ) == 0,
            "Cannot assign socket group"
        );
    }
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o660))?;
    // Deliberately handle one mutation at a time, with a bounded request lifetime.
    loop {
        let (stream, _) = listener.accept().await?;
        let policy = match authorization::Policy::load(Path::new(&policy_path)) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(%e, "policy invalid; denying operations");
                continue;
            }
        };
        let _ = handle_connection(stream, &policy).await;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::authorization::{Grant, Policy};
    use linuxpilot_shared::{Operation, ServiceAction};
    use std::os::unix::fs::PermissionsExt;

    async fn round_trip(policy: &Policy, payload: &[u8]) -> Option<HelperResponse> {
        let (server, mut client) = tokio::net::UnixStream::pair().unwrap();
        let policy_clone = Policy {
            api_uid: policy.api_uid,
            file_root: policy.file_root.clone(),
            grants: policy
                .grants
                .iter()
                .map(|g| Grant {
                    actor: g.actor.clone(),
                    permissions: g.permissions.clone(),
                })
                .collect(),
            services: policy.services.clone(),
        };
        let task = tokio::spawn(async move {
            handle_connection(server, &policy_clone).await.unwrap();
        });
        let _ = client.write_all(payload).await;
        let _ = client.shutdown().await;
        let mut resp = String::new();
        let _ = BufReader::new(&mut client).read_line(&mut resp).await;
        task.await.unwrap();
        if resp.is_empty() {
            None
        } else {
            Some(serde_json::from_str(&resp).unwrap())
        }
    }

    #[tokio::test]
    async fn ipc_enforces_peer_grants_allowlist_and_bounds() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("files");
        std::fs::create_dir(&root).unwrap();
        let file = root.join("item.txt");
        std::fs::write(&file, "hello").unwrap();
        let uid = unsafe { libc::geteuid() };
        let policy = Policy {
            api_uid: uid,
            file_root: root,
            services: vec!["nginx.service".into()],
            grants: vec![Grant {
                actor: "actor-1".into(),
                permissions: vec!["permissions.manage".into(), "services.manage".into()],
            }],
        };

        // Authorized chmod succeeds over IPC.
        let mut req = serde_json::to_vec(&HelperRequest {
            actor: "actor-1".into(),
            operation: Operation::Chmod {
                path: "item.txt".into(),
                mode: 0o640,
            },
        })
        .unwrap();
        req.push(b'\n');
        let ok = round_trip(&policy, &req).await.unwrap();
        assert!(ok.ok);
        assert_eq!(ok.code, "completed");
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o640
        );

        // Missing actor grant is denied explicitly.
        let mut denied_req = serde_json::to_vec(&HelperRequest {
            actor: "actor-2".into(),
            operation: Operation::Chmod {
                path: "item.txt".into(),
                mode: 0o600,
            },
        })
        .unwrap();
        denied_req.push(b'\n');
        let denied = round_trip(&policy, &denied_req).await.unwrap();
        assert!(!denied.ok);
        assert_eq!(denied.code, "os_grant_required");

        // Unlisted service unit is rejected independently of actor grant.
        let mut svc_req = serde_json::to_vec(&HelperRequest {
            actor: "actor-1".into(),
            operation: Operation::Service {
                name: "ssh.service".into(),
                action: ServiceAction::Restart,
            },
        })
        .unwrap();
        svc_req.push(b'\n');
        let rejected = round_trip(&policy, &svc_req).await.unwrap();
        assert!(!rejected.ok);
        assert_eq!(rejected.code, "operation_rejected");

        // Oversized (> 16 KiB) or malformed requests close without response.
        let huge = vec![b'a'; 16500];
        assert!(round_trip(&policy, &huge).await.is_none());
        assert!(round_trip(&policy, b"{not-json}\n").await.is_none());

        // Mismatched SO_PEERCRED uid is rejected before reading.
        let wrong_peer = Policy {
            api_uid: uid.saturating_add(1),
            file_root: policy.file_root.clone(),
            grants: vec![],
            services: vec![],
        };
        assert!(round_trip(&wrong_peer, &req).await.is_none());
    }
}
