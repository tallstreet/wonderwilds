//! PostgreSQL client connections with verified TLS (rustls) for cloud deployments
//! and Unix-socket compatibility for local development.
use postgres::{Client, Config, NoTls, config::Host, config::SslMode};
use rustls::RootCertStore;
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use tokio_postgres_rustls::MakeRustlsConnect;

const CA_CERT_ENV: &str = "WONDERWILDS_PG_CA_CERT";

#[derive(Debug)]
pub enum ConnectError {
    InvalidConfig,
    TlsConfig,
    Connect,
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedConnection {
    sanitized: String,
    disable_tls: bool,
    ca_cert_path: Option<String>,
}

/// Validates a PostgreSQL connection string for API startup.
///
/// Accepts either pure Unix-socket connections (local development) or TCP
/// connections that strictly require verified TLS (`sslmode=require`,
/// `verify-ca`, or `verify-full`). Rejects plaintext TCP, mixed Unix/TCP host
/// lists, and invalid or conflicting TLS parameters.
pub fn validate_connection(connection: &str) -> Result<(), ConnectError> {
    let env_ca = std::env::var(CA_CERT_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty());
    validate_connection_with_env_ca(connection, env_ca.as_deref())
}

fn validate_connection_with_env_ca(
    connection: &str,
    env_ca: Option<&str>,
) -> Result<(), ConnectError> {
    let parsed = parse_connection(connection, env_ca)?;
    let config = Config::from_str(&parsed.sanitized).map_err(|_| ConnectError::InvalidConfig)?;
    if config.get_hosts().is_empty() || !config.get_hostaddrs().is_empty() {
        return Err(ConnectError::InvalidConfig);
    }
    let all_unix = config
        .get_hosts()
        .iter()
        .all(|host| matches!(host, Host::Unix(_)));
    let all_tcp = config
        .get_hosts()
        .iter()
        .all(|host| matches!(host, Host::Tcp(_)));
    if all_unix {
        return Ok(());
    }
    if all_tcp && !parsed.disable_tls && config.get_ssl_mode() == SslMode::Require {
        return Ok(());
    }
    Err(ConnectError::InvalidConfig)
}

/// Connects to PostgreSQL using verified TLS (`rustls`) by default.
///
/// Supports libpq `sslmode` (`disable`, `prefer`, `require`, `verify-ca`,
/// `verify-full`) and custom CA bundles via `sslrootcert` in the connection
/// string or the `WONDERWILDS_PG_CA_CERT` environment variable (e.g., AWS
/// RDS/Aurora `global-bundle.pem`). Note that `rustls` always enforces full
/// certificate chain and hostname verification when TLS is negotiated.
pub fn connect(connection: &str) -> Result<Client, ConnectError> {
    let env_ca = std::env::var(CA_CERT_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty());
    connect_with_env_ca(connection, env_ca.as_deref())
}

fn connect_with_env_ca(connection: &str, env_ca: Option<&str>) -> Result<Client, ConnectError> {
    let parsed = parse_connection(connection, env_ca)?;
    let config = Config::from_str(&parsed.sanitized).map_err(|_| ConnectError::InvalidConfig)?;
    if parsed.disable_tls {
        return config.connect(NoTls).map_err(|_| ConnectError::Connect);
    }
    let tls_config = build_tls_config(parsed.ca_cert_path.as_deref())?;
    config
        .connect(MakeRustlsConnect::new(tls_config))
        .map_err(|_| ConnectError::Connect)
}

fn parse_connection(
    connection: &str,
    env_ca: Option<&str>,
) -> Result<ParsedConnection, ConnectError> {
    let trimmed = connection.trim();
    if trimmed.is_empty() {
        return Err(ConnectError::InvalidConfig);
    }
    let (sanitized, disable_tls, dsn_ca) =
        if trimmed.starts_with("postgres://") || trimmed.starts_with("postgresql://") {
            parse_uri(trimmed)?
        } else {
            parse_key_value(trimmed)?
        };
    let ca_cert_path = match (dsn_ca, env_ca.map(str::to_owned)) {
        (Some(a), Some(b)) if a != b => return Err(ConnectError::InvalidConfig),
        (Some(a), _) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    if disable_tls && ca_cert_path.is_some() {
        return Err(ConnectError::InvalidConfig);
    }
    Ok(ParsedConnection {
        sanitized,
        disable_tls,
        ca_cert_path,
    })
}

fn parse_uri(uri: &str) -> Result<(String, bool, Option<String>), ConnectError> {
    let Some((base, query)) = uri.split_once('?') else {
        return Ok((uri.to_owned(), false, None));
    };
    let mut kept = Vec::new();
    let mut disable_tls = false;
    let mut ca_cert_path = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let Some((key, value)) = pair.split_once('=') else {
            kept.push(pair.to_owned());
            continue;
        };
        match key {
            "sslmode" => {
                let decoded = percent_decode(value)?;
                let (normalized, disabled) = normalize_sslmode(&decoded)?;
                disable_tls = disabled;
                kept.push(format!("sslmode={normalized}"));
            }
            "sslrootcert" => {
                let decoded = percent_decode(value)?;
                if decoded.is_empty() {
                    return Err(ConnectError::InvalidConfig);
                }
                ca_cert_path = Some(decoded);
            }
            _ => kept.push(pair.to_owned()),
        }
    }
    let sanitized = if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    Ok((sanitized, disable_tls, ca_cert_path))
}

fn parse_key_value(input: &str) -> Result<(String, bool, Option<String>), ConnectError> {
    let mut kept = Vec::new();
    let mut disable_tls = false;
    let mut ca_cert_path = None;
    let mut chars = input.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' || c.is_whitespace() {
                break;
            }
            key.push(c);
            chars.next();
        }
        while let Some(&c) = chars.peek() {
            if !c.is_whitespace() {
                break;
            }
            chars.next();
        }
        if chars.next() != Some('=') {
            return Err(ConnectError::InvalidConfig);
        }
        while let Some(&c) = chars.peek() {
            if !c.is_whitespace() {
                break;
            }
            chars.next();
        }
        let (raw_value, value) = read_kv_value(&mut chars)?;
        match key.as_str() {
            "sslmode" => {
                let (normalized, disabled) = normalize_sslmode(&value)?;
                disable_tls = disabled;
                kept.push(format!("sslmode={normalized}"));
            }
            "sslrootcert" => {
                if value.is_empty() {
                    return Err(ConnectError::InvalidConfig);
                }
                ca_cert_path = Some(value);
            }
            _ => kept.push(format!("{key}={raw_value}")),
        }
    }
    Ok((kept.join(" "), disable_tls, ca_cert_path))
}

fn read_kv_value(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<(String, String), ConnectError> {
    let mut raw = String::new();
    let mut unquoted = String::new();
    if chars.peek() == Some(&'\'') {
        raw.push(chars.next().unwrap_or('\''));
        let mut closed = false;
        while let Some(c) = chars.next() {
            raw.push(c);
            if c == '\\' {
                let Some(escaped) = chars.next() else {
                    return Err(ConnectError::InvalidConfig);
                };
                raw.push(escaped);
                unquoted.push(escaped);
            } else if c == '\'' {
                closed = true;
                break;
            } else {
                unquoted.push(c);
            }
        }
        if !closed {
            return Err(ConnectError::InvalidConfig);
        }
    } else {
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            chars.next();
            raw.push(c);
            if c == '\\' {
                let Some(escaped) = chars.next() else {
                    return Err(ConnectError::InvalidConfig);
                };
                raw.push(escaped);
                unquoted.push(escaped);
            } else {
                unquoted.push(c);
            }
        }
    }
    Ok((raw, unquoted))
}

fn normalize_sslmode(value: &str) -> Result<(&'static str, bool), ConnectError> {
    match value {
        "disable" => Ok(("disable", true)),
        "prefer" => Ok(("prefer", false)),
        "require" | "verify-ca" | "verify-full" => Ok(("require", false)),
        _ => Err(ConnectError::InvalidConfig),
    }
}

fn percent_decode(input: &str) -> Result<String, ConnectError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(ConnectError::InvalidConfig);
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|_| ConnectError::InvalidConfig)?;
            let decoded = u8::from_str_radix(hex, 16).map_err(|_| ConnectError::InvalidConfig)?;
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ConnectError::InvalidConfig)
}

fn build_tls_config(ca_cert_path: Option<&str>) -> Result<rustls::ClientConfig, ConnectError> {
    let mut roots = RootCertStore::empty();
    if let Some(path) = ca_cert_path {
        load_ca_bundle(Path::new(path), &mut roots)?;
    } else {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| ConnectError::TlsConfig)?
        .with_root_certificates(roots)
        .with_no_client_auth()
        .pipe(Ok)
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

fn load_ca_bundle(path: &Path, roots: &mut RootCertStore) -> Result<(), ConnectError> {
    let iter = CertificateDer::pem_file_iter(path).map_err(|_| ConnectError::TlsConfig)?;
    let mut certs = Vec::new();
    for item in iter {
        let cert = item.map_err(|_| ConnectError::TlsConfig)?;
        certs.push(cert);
    }
    if certs.is_empty() {
        return Err(ConnectError::TlsConfig);
    }
    let (added, _) = roots.add_parsable_certificates(certs);
    if added == 0 {
        return Err(ConnectError::TlsConfig);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_aws_rds_verify_full_uri_with_ca_bundle() {
        let dsn = "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=verify-full&sslrootcert=/etc/ssl/certs/global-bundle.pem";
        let parsed = parse_connection(dsn, None).unwrap();
        assert_eq!(
            parsed.sanitized,
            "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=require"
        );
        assert!(!parsed.disable_tls);
        assert_eq!(
            parsed.ca_cert_path.as_deref(),
            Some("/etc/ssl/certs/global-bundle.pem")
        );
        assert!(Config::from_str(&parsed.sanitized).is_ok());
    }

    #[test]
    fn parses_percent_encoded_sslmode_in_uri() {
        let dsn = "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=verify%2Dfull";
        let parsed = parse_connection(dsn, None).unwrap();
        assert_eq!(
            parsed.sanitized,
            "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=require"
        );
        assert!(!parsed.disable_tls);
        assert!(Config::from_str(&parsed.sanitized).is_ok());
    }

    #[test]
    fn parses_kv_unix_socket_with_quoted_path() {
        let dsn = "host='/tmp/my socket' port=55433 dbname=wonderwilds_demo user=ww_demo_runtime";
        let parsed = parse_connection(dsn, None).unwrap();
        assert_eq!(parsed.sanitized, dsn);
        assert!(!parsed.disable_tls);
        assert_eq!(parsed.ca_cert_path, None);
        assert!(Config::from_str(&parsed.sanitized).is_ok());
    }

    #[test]
    fn parses_kv_unix_socket_with_escaped_space() {
        let dsn = r"host=/tmp/my\ socket port=55433 dbname=wonderwilds_demo user=ww_demo_runtime";
        let parsed = parse_connection(dsn, None).unwrap();
        assert_eq!(parsed.sanitized, dsn);
        assert!(!parsed.disable_tls);
        assert_eq!(parsed.ca_cert_path, None);
        assert!(Config::from_str(&parsed.sanitized).is_ok());
    }

    #[test]
    fn rejects_sslmode_disable_when_ca_cert_is_configured() {
        let dsn = "postgresql://ww_runtime:secret@db.internal:5432/wonderwilds?sslmode=disable";
        assert!(parse_connection(dsn, Some("/etc/ssl/rds.pem")).is_err());
    }

    #[test]
    fn rejects_conflicting_ca_cert_sources() {
        let dsn = "postgresql://ww_runtime:secret@db.internal:5432/wonderwilds?sslmode=verify-full&sslrootcert=/a.pem";
        assert!(parse_connection(dsn, Some("/b.pem")).is_err());
    }

    #[test]
    fn rejects_unknown_sslmode() {
        let dsn = "postgresql://ww_runtime:secret@db.internal:5432/wonderwilds?sslmode=allow";
        assert!(parse_connection(dsn, None).is_err());
    }

    #[test]
    fn builds_default_tls_config_with_webpki_roots() {
        assert!(build_tls_config(None).is_ok());
    }

    #[test]
    fn rejects_missing_or_empty_ca_bundle() {
        assert!(build_tls_config(Some("/nonexistent/rds-ca-bundle.pem")).is_err());
    }

    #[test]
    fn validates_unix_socket_and_tls_required_tcp_only() {
        assert!(
            validate_connection_with_env_ca(
                "host=/tmp/pgsocket port=55432 dbname=wonderwilds_dev",
                None
            )
            .is_ok()
        );
        assert!(
            validate_connection_with_env_ca(
                "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=verify-full&sslrootcert=/etc/ssl/certs/global-bundle.pem",
                None
            )
            .is_ok()
        );
        assert!(
            validate_connection_with_env_ca(
                "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=require",
                Some("/etc/ssl/certs/global-bundle.pem")
            )
            .is_ok()
        );
        assert!(
            validate_connection_with_env_ca(
                "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds",
                None
            )
            .is_err()
        );
        assert!(
            validate_connection_with_env_ca(
                "postgresql://ww_runtime:secret@cluster.example.rds.amazonaws.com:5432/wonderwilds?sslmode=disable",
                None
            )
            .is_err()
        );
        assert!(
            validate_connection_with_env_ca(
                "host=/tmp host=external.example user=unavailable sslmode=require",
                None
            )
            .is_err()
        );
    }
}
