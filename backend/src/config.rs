use serde::Deserialize;
use std::{net::SocketAddr, path::PathBuf};
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub bind: SocketAddr,
    pub public_origin: String,
    pub secure_cookies: bool,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
    pub file_root: PathBuf,
    pub helper_socket: PathBuf,
    pub sample_seconds: u64,
    pub retention_days: u64,
    pub audit_sink_path: Option<PathBuf>,
    pub audit_syslog: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8080".parse().unwrap(),
            public_origin: "http://127.0.0.1:8080".into(),
            secure_cookies: false,
            data_dir: "var".into(),
            web_dir: "frontend/dist".into(),
            file_root: "var/files".into(),
            helper_socket: "/run/linuxpilot/helper.sock".into(),
            sample_seconds: 3,
            retention_days: 7,
            audit_sink_path: None,
            audit_syslog: false,
        }
    }
}
impl Config {
    pub fn load() -> anyhow::Result<Self> {
        let mut args = std::env::args().skip(1);
        let cfg: Self = match args.next().as_deref() {
            None => Self::default(),
            Some("--config") => toml::from_str(&std::fs::read_to_string(
                args.next()
                    .ok_or_else(|| anyhow::anyhow!("--config needs a file"))?,
            )?)?,
            _ => anyhow::bail!("Usage: linuxpilot [--config FILE]"),
        };
        cfg.validate()?;
        Ok(cfg)
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            (2..=60).contains(&self.sample_seconds),
            "sample_seconds must be 2..60"
        );
        anyhow::ensure!(
            (1..=30).contains(&self.retention_days),
            "retention_days must be 1..30"
        );
        anyhow::ensure!(
            !self.public_origin.ends_with('/'),
            "public_origin must not have a trailing slash"
        );
        let uri: axum::http::Uri = self.public_origin.parse()?;
        anyhow::ensure!(
            uri.authority().is_some()
                && matches!(uri.scheme_str(), Some("http" | "https"))
                && uri.path() == "/"
                && uri.query().is_none(),
            "public_origin must be an HTTP(S) origin"
        );
        anyhow::ensure!(
            self.bind.ip().is_loopback() || self.secure_cookies,
            "non-loopback binding requires secure_cookies and HTTPS"
        );
        anyhow::ensure!(
            !self.secure_cookies || uri.scheme_str() == Some("https"),
            "secure cookies require HTTPS public_origin"
        );
        if let Some(sink) = &self.audit_sink_path {
            anyhow::ensure!(
                sink.is_absolute()
                    && sink.file_name().is_some()
                    && !sink
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir)),
                "audit_sink_path must be a clean absolute file path"
            );
            if let Ok(meta) = std::fs::symlink_metadata(sink) {
                anyhow::ensure!(
                    !meta.file_type().is_symlink() && meta.is_file(),
                    "audit_sink_path must be a regular file, not a symlink or directory"
                );
            }
        }
        Ok(())
    }
}
