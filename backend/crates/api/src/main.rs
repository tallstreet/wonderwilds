//! Local authored development API. Parent login is deliberately absent until a
//! reviewed provider is integrated; missing sessions fail closed.
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use wonderwilds_api::game::http::{AppState, router};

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
    let connection = std::env::var("WONDERWILDS_DATABASE_URL").ok();
    let origin =
        std::env::var("WONDERWILDS_ORIGIN").unwrap_or_else(|_| "https://wonderwilds.local".into());
    let state = AppState::development(connection, origin)
        .map_err(|_| "Invalid authored API development configuration")?
        .with_modal_story()?
        .with_workos_from_env()?;
    let addr = bind_addr(
        std::env::var("WONDERWILDS_BIND_ADDR").ok().as_deref(),
        std::env::var("WONDERWILDS_PORT").ok().as_deref(),
    )?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    if state.workos_enabled() {
        eprintln!("Wonderwilds API listening on {addr} (WorkOS AuthKit enabled)");
    } else {
        eprintln!(
            "Wonderwilds authored development API listening on {addr}; parent identity provider remains unconfigured"
        );
    }
    axum::serve(listener, router(state))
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
