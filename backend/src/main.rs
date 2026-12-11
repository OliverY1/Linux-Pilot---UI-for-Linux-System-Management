use linuxpilot::{
    app::{AppState, router},
    config::{Config, LogFormat},
};
use std::fmt;
use tracing::{Event, Subscriber, field::Visit};
use tracing_subscriber::{
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    registry::LookupSpan,
};

struct JsonFieldVisitor {
    fields: serde_json::Map<String, serde_json::Value>,
}

impl Visit for JsonFieldVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        self.fields.insert(
            field.name().to_string(),
            serde_json::json!(format!("{value:?}")),
        );
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }
}

struct JsonLineFormat;

impl<S, N> FormatEvent<S, N> for JsonLineFormat
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut visitor = JsonFieldVisitor {
            fields: serde_json::Map::new(),
        };
        event.record(&mut visitor);
        let meta = event.metadata();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut obj = serde_json::Map::new();
        obj.insert("timestamp".into(), serde_json::json!(ts));
        obj.insert("level".into(), serde_json::json!(meta.level().as_str()));
        obj.insert("target".into(), serde_json::json!(meta.target()));
        if let Some(msg) = visitor.fields.remove("message") {
            obj.insert("message".into(), msg);
        }
        if !visitor.fields.is_empty() {
            obj.insert("fields".into(), serde_json::Value::Object(visitor.fields));
        }
        let line = serde_json::Value::Object(obj).to_string();
        writeln!(writer, "{line}")
    }
}

fn init_logging(format: LogFormat) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "linuxpilot=info,tower_http=info".into());
    match format {
        LogFormat::Text => {
            tracing_subscriber::fmt().with_env_filter(filter).init();
        }
        LogFormat::Json => {
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .event_format(JsonLineFormat)
                .init();
        }
    }
}

async fn shutdown_signal() {
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("SIGTERM signal handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = sigterm.recv() => {}
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("linuxpilot {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--print-openapi") => {
            println!(
                "{}",
                serde_json::to_string_pretty(&linuxpilot::modules::openapi::document())?
            );
            return Ok(());
        }
        Some("--check-config") => {
            let cfg = match args.get(1).map(String::as_str) {
                None => Config::default(),
                Some("--config") => {
                    let path = args
                        .get(2)
                        .ok_or_else(|| anyhow::anyhow!("--config needs a file"))?;
                    anyhow::ensure!(args.len() == 3, "Unexpected extra arguments");
                    Config::load_file(std::path::Path::new(path))?
                }
                _ => anyhow::bail!("Usage: linuxpilot --check-config [--config FILE]"),
            };
            println!(
                "Configuration OK: bind={} public_origin={} trusted_proxies={} log_format={}",
                cfg.bind,
                cfg.public_origin,
                cfg.trusted_proxies.len(),
                cfg.log_format.as_str()
            );
            return Ok(());
        }
        _ => {}
    }

    // Neither filesystem initialization nor the HTTP listener may run as root.
    anyhow::ensure!(
        unsafe { libc::geteuid() } != 0,
        "The API must run as an unprivileged user"
    );
    unsafe {
        libc::umask(0o077);
    }
    let config = Config::load()?;
    init_logging(config.log_format);
    let bind = config.bind;
    let state = AppState::initialize(config).await?;
    let db_for_shutdown = state.db.clone();
    linuxpilot::modules::monitoring::start(state.clone());
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(
        %bind,
        helper = %state.config.helper_socket.display(),
        trusted_proxies = state.config.trusted_proxies.len(),
        "LinuxPilot listening; sign in with a Linux account"
    );
    let _ = linuxpilot_shared::notify::sd_notify("READY=1");
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        shutdown_signal().await;
        let _ = linuxpilot_shared::notify::sd_notify("STOPPING=1");
        tracing::info!("LinuxPilot shutting down gracefully");
    })
    .await?;
    // Flush SQLite WAL frames cleanly before exit.
    let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&db_for_shutdown)
        .await;
    db_for_shutdown.close().await;
    Ok(())
}
