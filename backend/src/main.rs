use linuxpilot::{
    app::{AppState, router},
    config::Config,
};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Neither filesystem initialization nor the HTTP listener may run as root.
    anyhow::ensure!(
        unsafe { libc::geteuid() } != 0,
        "The API must run as an unprivileged user"
    );
    unsafe {
        libc::umask(0o077);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "linuxpilot=info,tower_http=info".into()),
        )
        .init();
    let config = Config::load()?;
    let bind = config.bind;
    let state = AppState::initialize(config).await?;
    linuxpilot::modules::monitoring::start(state.clone());
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, helper = %state.config.helper_socket.display(), "LinuxPilot listening; sign in with a Linux account");
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
