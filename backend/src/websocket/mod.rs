use crate::{
    app::AppState,
    auth::{self, Auth},
    error::{ApiError, ApiQuery, ApiResult},
    modules::inventory,
};
use axum::{
    extract::{State, WebSocketUpgrade, ws::Message},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};
fn check_origin(s: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    if headers.get("origin").and_then(|v| v.to_str().ok()) != Some(&s.config.public_origin) {
        return Err(ApiError::forbidden());
    }
    Ok(())
}
pub async fn metrics(
    State(s): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    auth.require("system.read")?;
    check_origin(&s, &headers)?;
    let permit = s.websocket_slots.clone().try_acquire_owned().map_err(|_| {
        ApiError(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "websocket_limit",
            "Live connection limit reached; use polling".into(),
        )
    })?;
    Ok(ws.max_message_size(4096).max_frame_size(4096).on_upgrade(move |mut socket|async move {
        let _permit=permit;
        let mut rx=s.metrics_tx.subscribe();
        let mut validation=tokio::time::interval(std::time::Duration::from_secs(5));
        loop {tokio::select! {
            _=validation.tick()=>{if auth::from_hash(&s,&auth.session_hash).await.and_then(|a|a.require("system.read")).is_err() {let _=socket.send(Message::Close(None)).await;break;}},
            message=rx.recv()=>match message {
                Ok(m)=>if let Ok(text)=serde_json::to_string(&m)&& tokio::time::timeout(std::time::Duration::from_secs(5),socket.send(Message::Text(text.into()))).await.map_or(true,|r|r.is_err()){break;},
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>continue,Err(_)=>break,
            },
            incoming=socket.recv()=>{match incoming {Some(Ok(Message::Ping(data)))=>{let _=socket.send(Message::Pong(data)).await;},Some(Ok(Message::Pong(_)))=>{},_=>break}}
        }}
    }))
}
#[derive(Deserialize)]
pub struct LogStreamQuery {
    pub unit: Option<String>,
    pub priority: Option<u8>,
    #[serde(default)]
    pub boot: bool,
}
pub async fn logs(
    State(s): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    ApiQuery(q): ApiQuery<LogStreamQuery>,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    auth.require("logs.read")?;
    check_origin(&s, &headers)?;
    inventory::validate_log_filters(q.unit.as_deref(), q.priority, None, None)?;
    if !std::path::Path::new("/usr/bin/journalctl").is_file() {
        return Err(ApiError::unsupported(
            "Required OS tool /usr/bin/journalctl is not installed",
        ));
    }
    let permit = s
        .log_websocket_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            ApiError(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "websocket_limit",
                "Live log stream limit reached; use polling".into(),
            )
        })?;
    let mut args = vec![
        "--no-pager".into(),
        "-o".into(),
        "json".into(),
        "-f".into(),
        "-n".into(),
        "0".into(),
    ];
    args.extend(inventory::journalctl_filter_args(
        q.unit.as_deref(),
        q.priority,
        None,
        q.boot,
    ));
    Ok(ws
        .max_message_size(4096)
        .max_frame_size(4096)
        .on_upgrade(move |mut socket| async move {
            let _permit = permit;
            let mut child = match Command::new("/usr/bin/journalctl")
                .args(&args)
                .env_clear()
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(c) => c,
                Err(_) => {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
            };
            let Some(stdout) = child.stdout.take() else {
                return;
            };
            let mut lines = BufReader::new(stdout).lines();
            let mut validation = tokio::time::interval(std::time::Duration::from_secs(5));
            loop {
                tokio::select! {
                    _ = validation.tick() => {
                        if auth::from_hash(&s, &auth.session_hash)
                            .await
                            .and_then(|a| a.require("logs.read"))
                            .is_err()
                        {
                            let _ = socket.send(Message::Close(None)).await;
                            break;
                        }
                    }
                    line = lines.next_line() => match line {
                        Ok(Some(raw)) => {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
                                && let Ok(text) = serde_json::to_string(&inventory::parse_journal_entry(&v))
                                && tokio::time::timeout(
                                    std::time::Duration::from_secs(5),
                                    socket.send(Message::Text(text.into())),
                                )
                                .await
                                .map_or(true, |r| r.is_err())
                            {
                                break;
                            }
                        }
                        _ => break,
                    },
                    incoming = socket.recv() => match incoming {
                        Some(Ok(Message::Ping(data))) => {
                            let _ = socket.send(Message::Pong(data)).await;
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        _ => break,
                    }
                }
            }
            let _ = child.kill().await;
        }))
}
