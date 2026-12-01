//! Registry Manager server: loads config, migrates the database, and serves
//! the API (and the SPA when `REGISTRY_WEB_DIR` is set).

use anyhow::Context;
use domain::AppConfig;
use storage::{SecretBox, Store};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    let config = AppConfig::load()?;
    reject_sample_secrets(&config)?;
    tracing::info!(%VERSION, "registry-manager starting");

    let proxies = api::TrustedProxies::parse(&config.server.trusted_proxies)
        .context("REGISTRY_SERVER__TRUSTED_PROXIES")?;
    tracing::info!(trusted_proxies = ?proxies.nets(), "client address headers believed from loopback and these ranges");

    let secrets = SecretBox::from_base64(&config.secret_key)?;
    tracing::info!(url = %redact(&config.database.url), "connecting to database");
    let store = Store::connect(
        &config.database.url,
        config.database.max_connections,
        secrets,
    )
    .await
    .context("database init failed")?;

    if config.audit.retention_days > 0 {
        tokio::spawn(prune_audit(store.clone(), config.audit.retention_days));
    }

    let state = api::AppState::new(
        store,
        &config.jwt.secret,
        config.jwt.access_expiration,
        config.vultr.clone(),
        config.web_dir.clone(),
    )
    .context("http client init failed")?
    .with_dockerhub_base(&config.dockerhub.api_base)
    .with_trusted_proxies(proxies);

    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    tracing::info!(%addr, "listening");

    api::serve(listener, api::router(state), shutdown_signal())
        .await
        .context("server error")?;
    tracing::info!("shutdown complete");
    Ok(())
}
/// Refuse the documented sample secrets: an operator who runs without
/// setting their own keys gets a server anyone can forge sessions for.
fn reject_sample_secrets(config: &AppConfig) -> anyhow::Result<()> {
    // The compose file's local-only defaults.
    const SAMPLE_JWT: &str = "change-me-local-only";
    const SAMPLE_KEY_B64: &str = "bG9jYWwtZGV2LW9ubHktMzItYnl0ZS1rZXktISEhISE=";
    let mut offenders = Vec::new();
    if config.jwt.secret == SAMPLE_JWT {
        offenders.push("REGISTRY_JWT__SECRET");
    }
    if config.secret_key.trim() == SAMPLE_KEY_B64 {
        offenders.push("REGISTRY_SECRET_KEY");
    }
    anyhow::ensure!(
        offenders.is_empty(),
        "refusing to start with the sample value(s) for {}; generate real ones, e.g. with `openssl rand -base64 32`",
        offenders.join(" and ")
    );
    Ok(())
}

/// Delete audit entries older than `days`, at start and then once a day.
async fn prune_audit(store: Store, days: u32) {
    let mut every_day = tokio::time::interval(std::time::Duration::from_secs(24 * 3600));
    loop {
        every_day.tick().await;
        let cutoff = chrono::Utc::now() - chrono::Duration::days(i64::from(days));
        match store.prune_audit(cutoff.timestamp_millis()).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(deleted = n, days, "pruned audit log"),
            Err(e) => tracing::warn!(error = %e, "audit log prune failed"),
        }
    }
}

fn init_tracing() {
    use tracing_subscriber::{fmt, EnvFilter};
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

/// Hide the password in a database URL for logging.
fn redact(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(s), Some(at)) if s + 3 < at => {
            let user = url[s + 3..at].split(':').next().unwrap_or("");
            format!("{}{user}:****{}", &url[..s + 3], &url[at..])
        }
        _ => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_the_password() {
        assert_eq!(
            redact("postgres://reg:secret@localhost:5432/reg"),
            "postgres://reg:****@localhost:5432/reg"
        );
        assert_eq!(redact("postgres://localhost/db"), "postgres://localhost/db");
    }
}
