mod authorization;
mod operations;
use linuxpilot_shared::{HelperRequest, HelperResponse};
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::Path,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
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
        let (mut stream, _) = listener.accept().await?;
        let policy = match authorization::Policy::load(Path::new(&policy_path)) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(%e,"policy invalid; denying operations");
                continue;
            }
        };
        let peer = stream.peer_cred()?;
        if peer.uid() != policy.api_uid {
            tracing::warn!(uid = peer.uid(), "IPC peer denied");
            continue;
        }
        let mut line = String::new();
        let read = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            BufReader::new(&mut stream).take(16385).read_line(&mut line),
        )
        .await;
        if !matches!(read,Ok(Ok(n)) if n>0&&n<=16384) || !line.ends_with('\n') {
            continue;
        }
        let request: HelperRequest = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                continue;
            }
        };
        let permission = request.operation.permission();
        let target = request.operation.target();
        let response = if !policy.authorize(peer.uid(), &request.actor, permission) {
            HelperResponse{ok:false,code:"os_grant_required".into(),message:"The OS administrator has not granted this operation to this application account".into()}
        } else {
            match operations::execute(request.operation, &policy).await {
                Ok(()) => HelperResponse {
                    ok: true,
                    code: "completed".into(),
                    message: "Operation completed".into(),
                },
                Err(e) => {
                    tracing::warn!(error=%e,"privileged operation rejected");
                    HelperResponse {
                        ok: false,
                        code: "operation_rejected".into(),
                        message: e.to_string(),
                    }
                }
            }
        };
        tracing::info!(actor=%request.actor,operation=permission,target=%target,ok=response.ok,"privileged operation");
        let mut response = serde_json::to_vec(&response)?;
        response.push(b'\n');
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            stream.write_all(&response),
        )
        .await;
    }
}
