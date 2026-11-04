use crate::{
    app::AppState,
    auth::{self, Auth},
    error::{ApiError, ApiResult},
};
use axum::{
    extract::{State, WebSocketUpgrade, ws::Message},
    http::HeaderMap,
    response::Response,
};
pub async fn metrics(
    State(s): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    auth.require("system.read")?;
    if headers.get("origin").and_then(|v| v.to_str().ok()) != Some(&s.config.public_origin) {
        return Err(ApiError::forbidden());
    }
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
