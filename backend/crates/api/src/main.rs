//! Local authored development API. Parent login is deliberately absent until a
//! reviewed provider is integrated; missing sessions fail closed.
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use wonderwilds_api::game::http::{AppState, router};

#[derive(serde::Deserialize)]
struct DatabaseSecret {
    engine: String,
    host: String,
    port: Option<u16>,
    dbname: String,
    username: String,
    password: String,
}

fn database_connection(
    url: Option<String>,
    secret: Option<&str>,
) -> Result<Option<String>, &'static str> {
    let Some(secret) = secret else { return Ok(url) };
    if url.is_some() {
        return Err("Set only one of WONDERWILDS_DATABASE_URL or WONDERWILDS_DATABASE_SECRET");
    }
    let invalid = "Invalid WONDERWILDS_DATABASE_SECRET";
    let secret: DatabaseSecret = serde_json::from_str(secret).map_err(|_| invalid)?;
    let port = secret.port.unwrap_or(5432);
    if secret.engine != "postgres"
        || port == 0
        || secret.host.is_empty()
        || !secret
            .host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        || [&secret.dbname, &secret.username, &secret.password]
            .iter()
            .any(|value| value.is_empty() || value.contains('\0'))
    {
        return Err(invalid);
    }
    let quote = |value: &str| format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"));
    Ok(Some(format!(
        "host={} port={port} dbname={} user={} password={} sslmode=require",
        secret.host,
        quote(&secret.dbname),
        quote(&secret.username),
        quote(&secret.password),
    )))
}

fn bind_addr(host: Option<&str>, port: Option<&str>) -> Result<SocketAddr, String> {
    let ip: IpAddr = match host.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value
            .parse()
            .map_err(|_| format!("Invalid WONDERWILDS_BIND_ADDR: {value}"))?,
        None => IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let port: u16 = match port.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value
            .parse()
            .map_err(|_| format!("Invalid WONDERWILDS_PORT: {value}"))?,
        None => 3001,
    };
    Ok(SocketAddr::new(ip, port))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secret = std::env::var_os("WONDERWILDS_DATABASE_SECRET")
        .map(|value| {
            value
                .into_string()
                .map_err(|_| "Invalid WONDERWILDS_DATABASE_SECRET")
        })
        .transpose()?;
    let connection = database_connection(
        std::env::var("WONDERWILDS_DATABASE_URL").ok(),
        secret.as_deref(),
    )?;
    let origin =
        std::env::var("WONDERWILDS_ORIGIN").unwrap_or_else(|_| "http://127.0.0.1:5173".into());
    let state = AppState::development(connection, origin)
        .map_err(|_| "Invalid authored API development configuration")?
        .with_modal_story()?
        .with_workos_from_env()?
        .with_client_address_source_from_env()?
        .with_presence_sns_from_env()
        .await?;
    let addr = bind_addr(
        std::env::var("WONDERWILDS_BIND_ADDR").ok().as_deref(),
        std::env::var("WONDERWILDS_PORT").ok().as_deref(),
    )?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    state.spawn_auth_retention();
    if state.workos_enabled() {
        eprintln!("Wonderwilds API listening on {addr} (WorkOS AuthKit enabled)");
    } else {
        eprintln!(
            "Wonderwilds authored development API listening on {addr}; parent identity provider remains unconfigured"
        );
    }
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_rotated_secret_without_altering_credentials() {
        let secret = serde_json::json!({
            "engine": "postgres",
            "host": "cluster.example.rds.amazonaws.com",
            "dbname": "wonderwilds",
            "username": "ww_runtime",
            "password": "example @:%'\\ password",
            "dbClusterIdentifier": "wonderwilds"
        });
        let connection = database_connection(None, Some(&secret.to_string()))
            .unwrap()
            .unwrap();
        wonderwilds_api::db::validate_connection(&connection).unwrap();
        let parsed: postgres::Config = connection.parse().unwrap();
        assert_eq!(parsed.get_user(), Some("ww_runtime"));
        assert_eq!(
            parsed.get_password(),
            secret["password"].as_str().map(str::as_bytes)
        );
        assert_eq!(parsed.get_ports(), &[5432]);
        assert_eq!(parsed.get_ssl_mode(), postgres::config::SslMode::Require);
    }

    #[test]
    fn preserves_legacy_urls_and_rejects_ambiguous_or_malformed_config() {
        let url = "host=/tmp/pgsocket dbname=wonderwilds".to_owned();
        assert_eq!(
            database_connection(Some(url.clone()), None),
            Ok(Some(url.clone()))
        );
        assert!(database_connection(Some(url), Some("{}")).is_err());
        assert_eq!(
            database_connection(None, Some("{}")),
            Err("Invalid WONDERWILDS_DATABASE_SECRET")
        );
    }

    #[test]
    fn defaults_to_loopback_3001() {
        assert_eq!(
            bind_addr(None, None).unwrap(),
            SocketAddr::from(([127, 0, 0, 1], 3001))
        );
    }

    #[test]
    fn accepts_container_bind_addr_and_custom_port() {
        assert_eq!(
            bind_addr(Some("0.0.0.0"), Some("8080")).unwrap(),
            SocketAddr::from(([0, 0, 0, 0], 8080))
        );
    }

    #[test]
    fn rejects_invalid_bind_addr_or_port() {
        assert!(bind_addr(Some("not-an-ip"), None).is_err());
        assert!(bind_addr(None, Some("70000")).is_err());
    }
}
