//! WorkOS AuthKit OAuth 2.0 authentication adapter and HTTP handlers.
//!
//! Exchanges verified WorkOS User Management authorization codes server-to-server,
//! maps `(issuer="workos", subject=user.id)` to an isolated PostgreSQL parent and
//! default player profile, and issues HttpOnly session + CSRF cookies.
//! Contact data (email/name) is intentionally not duplicated into the game database.

use crate::game::{Error, http::AppState};
use crate::identity::{
    constant_time_eq,
    postgres::{
        ChildProfile, MAX_PROFILES_PER_PARENT, PostgresIdentity, RepositoryError, SessionSummary,
        allowed_configured_origin, validate_display_name,
    },
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

pub const WORKOS_ISSUER: &str = "workos";
pub const ANONYMOUS_ISSUER: &str = "anonymous";
pub const SESSION_COOKIE: &str = "wonderwilds_session";
pub const CSRF_COOKIE: &str = "wonderwilds_csrf";
pub const AUTH_STATE_COOKIE: &str = "wonderwilds_auth_state";
const AUTH_STATE_TTL_SECONDS: u64 = 600;
const SESSION_TTL_SECONDS: u64 = 24 * 60 * 60;
/// Expired sessions and unreachable guest households are kept this long.
pub const AUTH_RETENTION_SECONDS: u64 = 7 * 24 * 60 * 60;
/// Daily, like the deletion worker, so an idle Aurora cluster can stay paused.
pub const AUTH_RETENTION_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const AUTH_RETENTION_BATCH: u32 = 500;
const AUTH_RETENTION_MAX_BATCHES: u32 = 200;
const DEFAULT_WORKOS_API_BASE: &str = "https://api.workos.com";
const DEFAULT_WORKOS_PROVIDER: &str = "authkit";

#[derive(Clone, PartialEq, Eq)]
pub struct WorkOsConfig {
    pub api_key: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub api_base: String,
    pub provider: String,
}

impl fmt::Debug for WorkOsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkOsConfig")
            .field("api_key", &"<redacted>")
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .field("api_base", &self.api_base)
            .field("provider", &self.provider)
            .finish()
    }
}

impl WorkOsConfig {
    pub fn from_env(origin: &str) -> Result<Option<Self>, &'static str> {
        let api_key = env_non_empty("WORKOS_API_KEY");
        let client_id = env_non_empty("WORKOS_CLIENT_ID");
        match (api_key, client_id) {
            (None, None) => Ok(None),
            (Some(_), None) | (None, Some(_)) => {
                Err("WORKOS_API_KEY and WORKOS_CLIENT_ID must both be set")
            }
            (Some(api_key), Some(client_id)) => {
                let redirect_uri = env_non_empty("WORKOS_REDIRECT_URI").unwrap_or_else(|| {
                    format!("{}/api/v1/auth/callback", origin.trim_end_matches('/'))
                });
                let api_base = env_non_empty("WORKOS_API_BASE")
                    .unwrap_or_else(|| DEFAULT_WORKOS_API_BASE.into());
                let provider = env_non_empty("WORKOS_PROVIDER")
                    .unwrap_or_else(|| DEFAULT_WORKOS_PROVIDER.into());
                Self::new(api_key, client_id, redirect_uri, api_base, provider).map(Some)
            }
        }
    }

    pub fn new(
        api_key: String,
        client_id: String,
        redirect_uri: String,
        api_base: String,
        provider: String,
    ) -> Result<Self, &'static str> {
        let api_key = api_key.trim().to_string();
        let client_id = client_id.trim().to_string();
        let redirect_uri = redirect_uri.trim().to_string();
        let api_base = api_base.trim().trim_end_matches('/').to_string();
        let provider = provider.trim().to_string();
        if api_key.is_empty() || client_id.is_empty() || provider.is_empty() {
            return Err("Invalid WorkOS configuration");
        }
        if !allowed_configured_origin(&redirect_uri) {
            return Err("WORKOS_REDIRECT_URI must use https or loopback http");
        }
        if !allowed_configured_origin(&api_base) {
            return Err("WORKOS_API_BASE must use https or loopback http");
        }
        Ok(Self {
            api_key,
            client_id,
            redirect_uri,
            api_base,
            provider,
        })
    }

    pub fn authorize_url(&self, state: &str, screen_hint: Option<&str>) -> String {
        let mut url = format!(
            "{}/user_management/authorize?response_type=code&client_id={}&redirect_uri={}&state={}&provider={}",
            self.api_base,
            percent_encode(&self.client_id),
            percent_encode(&self.redirect_uri),
            percent_encode(state),
            percent_encode(&self.provider),
        );
        if let Some(hint) = screen_hint {
            url.push_str("&screen_hint=");
            url.push_str(&percent_encode(hint));
        }
        url
    }

    pub fn exchange_code(&self, code: &str) -> Result<VerifiedWorkOsUser, Error> {
        if code.is_empty() || code.len() > 2048 {
            return Err(Error::InvalidInput);
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::Unavailable)?;
        let url = format!("{}/user_management/authenticate", self.api_base);
        let response = client
            .post(&url)
            .json(&json!({
                "grant_type": "authorization_code",
                "client_id": self.client_id,
                "client_secret": self.api_key,
                "code": code,
            }))
            .send()
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        if !status.is_success() {
            eprintln!(
                "WorkOS authorization code exchange returned HTTP {}",
                status.as_u16()
            );
            return Err(if status.is_client_error() {
                Error::Unauthenticated
            } else {
                Error::Unavailable
            });
        }
        let payload: WorkOsAuthResponse = response.json().map_err(|_| {
            eprintln!("WorkOS authorization code exchange returned an invalid user response");
            Error::Unauthenticated
        })?;
        let user_id = payload.user.id.trim().to_string();
        if user_id.is_empty() || user_id.len() > 256 {
            eprintln!("WorkOS authorization code exchange returned an invalid user ID");
            return Err(Error::Unauthenticated);
        }
        Ok(VerifiedWorkOsUser { id: user_id })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedWorkOsUser {
    pub id: String,
}

#[derive(Deserialize)]
struct WorkOsAuthResponse {
    user: WorkOsUserPayload,
}

#[derive(Deserialize)]
struct WorkOsUserPayload {
    id: String,
}

pub trait AuthStore: Send + Sync {
    fn create_auth_state(
        &self,
        state_digest: &[u8; 32],
        expires_at: u64,
        pending_age: Option<u8>,
    ) -> Result<(), Error>;
    fn consume_auth_state(&self, state_digest: &[u8; 32]) -> Result<(bool, Option<u8>), Error>;
    fn complete_verified_login(
        &self,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), Error>;
    #[allow(clippy::too_many_arguments)]
    fn upgrade_anonymous_to_verified_login(
        &self,
        previous_token_digest: Option<&[u8; 32]>,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), Error> {
        let result = self.complete_verified_login(
            issuer,
            subject,
            token_digest,
            csrf_digest,
            expires_at,
            reauthenticated_at,
        )?;
        if let Some(prev) = previous_token_digest {
            let _ = self.revoke_session(prev);
        }
        Ok(result)
    }
    fn lookup_session_context(
        &self,
        token_digest: &[u8; 32],
        now: u64,
    ) -> Result<Option<SessionSummary>, Error>;
    fn revoke_session(&self, token_digest: &[u8; 32]) -> Result<(), Error>;
    fn list_profiles(&self, _parent_id: &str) -> Result<Vec<ChildProfile>, Error> {
        Err(Error::Unavailable)
    }
    fn create_child_profile(&self, _parent_id: &str, _display_name: &str) -> Result<String, Error> {
        Err(Error::Unavailable)
    }
    fn rename_child_profile(
        &self,
        _parent_id: &str,
        _profile_id: &str,
        _display_name: &str,
    ) -> Result<(), Error> {
        Err(Error::Unavailable)
    }
    fn rollback_child_profile(&self, _parent_id: &str, _profile_id: &str) -> Result<(), Error> {
        Ok(())
    }
    /// Deletes one batch of expired sessions, auth states, and guest parents
    /// whose sessions all ended more than `retention_seconds` ago.
    fn purge_expired_auth(
        &self,
        _retention_seconds: u64,
        _batch_size: u32,
    ) -> Result<AuthRetentionPurge, Error> {
        Ok(AuthRetentionPurge::default())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthRetentionPurge {
    pub sessions: u64,
    pub guest_parents: u64,
    pub auth_states: u64,
}

impl AuthRetentionPurge {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl fmt::Display for AuthRetentionPurge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} sessions, {} guest parents, {} auth states",
            self.sessions, self.guest_parents, self.auth_states
        )
    }
}

/// Drains expired auth data in bounded batches; run from a blocking executor.
pub fn run_auth_retention(store: &dyn AuthStore) -> Result<AuthRetentionPurge, Error> {
    let mut total = AuthRetentionPurge::default();
    for _ in 0..AUTH_RETENTION_MAX_BATCHES {
        let batch = store.purge_expired_auth(AUTH_RETENTION_SECONDS, AUTH_RETENTION_BATCH)?;
        total.sessions += batch.sessions;
        total.guest_parents += batch.guest_parents;
        total.auth_states += batch.auth_states;
        let limit = u64::from(AUTH_RETENTION_BATCH);
        if batch.sessions < limit && batch.guest_parents < limit && batch.auth_states < limit {
            break;
        }
    }
    Ok(total)
}

pub struct PostgresAuthStore {
    connection: String,
}

impl PostgresAuthStore {
    pub fn new(connection: String) -> Self {
        Self { connection }
    }

    fn connect(&self) -> Result<PostgresIdentity, Error> {
        let client = crate::db::connect(&self.connection).map_err(|_| Error::Unavailable)?;
        Ok(PostgresIdentity::new(client))
    }
}

impl AuthStore for PostgresAuthStore {
    fn create_auth_state(
        &self,
        state_digest: &[u8; 32],
        expires_at: u64,
        pending_age: Option<u8>,
    ) -> Result<(), Error> {
        self.connect()?
            .create_auth_state_with_age(state_digest, expires_at, pending_age)
            .map_err(map_repo_error)
    }

    fn consume_auth_state(&self, state_digest: &[u8; 32]) -> Result<(bool, Option<u8>), Error> {
        self.connect()?
            .consume_auth_state_with_age(state_digest)
            .map_err(map_repo_error)
    }

    fn complete_verified_login(
        &self,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), Error> {
        self.connect()?
            .complete_verified_login(
                issuer,
                subject,
                token_digest,
                csrf_digest,
                expires_at,
                reauthenticated_at,
            )
            .map_err(map_repo_error)
    }

    fn upgrade_anonymous_to_verified_login(
        &self,
        previous_token_digest: Option<&[u8; 32]>,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), Error> {
        self.connect()?
            .upgrade_anonymous_to_verified_login(
                previous_token_digest,
                issuer,
                subject,
                token_digest,
                csrf_digest,
                expires_at,
                reauthenticated_at,
            )
            .map_err(map_repo_error)
    }

    fn lookup_session_context(
        &self,
        token_digest: &[u8; 32],
        now: u64,
    ) -> Result<Option<SessionSummary>, Error> {
        self.connect()?
            .lookup_session_context(token_digest, now)
            .map_err(map_repo_error)
    }

    fn revoke_session(&self, token_digest: &[u8; 32]) -> Result<(), Error> {
        self.connect()?
            .revoke_session(token_digest)
            .map_err(map_repo_error)
    }

    fn list_profiles(&self, parent_id: &str) -> Result<Vec<ChildProfile>, Error> {
        self.connect()?
            .list_profiles(parent_id)
            .map_err(map_repo_error)
    }

    fn create_child_profile(&self, parent_id: &str, display_name: &str) -> Result<String, Error> {
        self.connect()?
            .create_child_profile(parent_id, display_name)
            .map_err(map_repo_error)
    }

    fn rename_child_profile(
        &self,
        parent_id: &str,
        profile_id: &str,
        display_name: &str,
    ) -> Result<(), Error> {
        self.connect()?
            .rename_child_profile(parent_id, profile_id, display_name)
            .map_err(map_repo_error)
    }

    fn rollback_child_profile(&self, parent_id: &str, profile_id: &str) -> Result<(), Error> {
        self.connect()?
            .rollback_child_profile(parent_id, profile_id)
            .map_err(map_repo_error)
    }

    fn purge_expired_auth(
        &self,
        retention_seconds: u64,
        batch_size: u32,
    ) -> Result<AuthRetentionPurge, Error> {
        self.connect()?
            .purge_expired_auth(retention_seconds, batch_size)
            .map_err(map_repo_error)
    }
}

pub struct DisabledAuthStore;

impl AuthStore for DisabledAuthStore {
    fn create_auth_state(&self, _: &[u8; 32], _: u64, _: Option<u8>) -> Result<(), Error> {
        Err(Error::Unavailable)
    }
    fn consume_auth_state(&self, _: &[u8; 32]) -> Result<(bool, Option<u8>), Error> {
        Err(Error::Unavailable)
    }
    fn complete_verified_login(
        &self,
        _: &str,
        _: &str,
        _: &[u8; 32],
        _: &[u8; 32],
        _: u64,
        _: u64,
    ) -> Result<(String, String), Error> {
        Err(Error::Unavailable)
    }
    fn lookup_session_context(
        &self,
        _: &[u8; 32],
        _: u64,
    ) -> Result<Option<SessionSummary>, Error> {
        Ok(None)
    }
    fn revoke_session(&self, _: &[u8; 32]) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Clone)]
pub struct AuthService {
    pub workos: Option<WorkOsConfig>,
    pub store: Arc<dyn AuthStore>,
    pub origin: String,
}

impl AuthService {
    pub fn secure_cookies(&self) -> bool {
        self.origin.starts_with("https://")
    }
}

#[derive(Deserialize)]
pub(crate) struct LoginQuery {
    age: Option<u16>,
    screen_hint: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

fn same_origin_signup(headers: &HeaderMap, allowed_origin: &str) -> bool {
    if let Some(site) = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    {
        if site != "same-origin" {
            return false;
        }
        if let Some(referer) = headers.get(header::REFERER).and_then(|v| v.to_str().ok()) {
            return referer == allowed_origin
                || referer
                    .strip_prefix(allowed_origin)
                    .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'));
        }
        return true;
    }
    headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|referer| {
            referer == allowed_origin
                || referer
                    .strip_prefix(allowed_origin)
                    .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'))
        })
}

pub(crate) async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LoginQuery>,
) -> Result<Response, Error> {
    let Some(workos) = state.auth_service.workos.clone() else {
        return Err(Error::Unavailable);
    };
    let screen_hint = match query.screen_hint.as_deref().map(str::trim) {
        Some("sign-up") => Some("sign-up".to_owned()),
        Some("sign-in") => Some("sign-in".to_owned()),
        Some(_) => return Err(Error::InvalidInput),
        None => None,
    };
    let pending_age = match query.age {
        Some(v) if (4..=12).contains(&v) => {
            if screen_hint.as_deref() != Some("sign-up") {
                return Err(Error::InvalidInput);
            }
            if !same_origin_signup(&headers, &state.auth_service.origin) {
                return Err(Error::Forbidden);
            }
            Some(v as u8)
        }
        Some(_) => return Err(Error::InvalidInput),
        None => None,
    };
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = now_seconds()?;
        let state_token = random_hex_token()?;
        let state_digest = sha256_bytes(&state_token);
        auth_service.store.create_auth_state(
            &state_digest,
            now + AUTH_STATE_TTL_SECONDS,
            pending_age,
        )?;
        let redirect_to = workos.authorize_url(&state_token, screen_hint.as_deref());
        let cookie = build_cookie(
            AUTH_STATE_COOKIE,
            &state_token,
            "/api/v1/auth",
            "Lax",
            AUTH_STATE_TTL_SECONDS,
            auth_service.secure_cookies(),
        );
        redirect_response(&redirect_to, &[cookie])
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, Error> {
    let Some(workos) = state.auth_service.workos.clone() else {
        return Err(Error::Unavailable);
    };
    let code = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.len() <= 2048)
        .ok_or(Error::InvalidInput)?
        .to_string();
    let returned_state = query
        .state
        .as_deref()
        .map(str::trim)
        .filter(|v| v.len() >= 32 && v.len() <= 256)
        .ok_or_else(|| {
            eprintln!("WorkOS callback rejected: missing or invalid state parameter");
            Error::Unauthenticated
        })?
        .to_string();
    let cookie_state = extract_cookie(&headers, AUTH_STATE_COOKIE)
        .ok_or_else(|| {
            eprintln!("WorkOS callback rejected: missing or ambiguous state cookie");
            Error::Unauthenticated
        })?
        .to_string();
    if !constant_time_eq(&sha256_bytes(&returned_state), &sha256_bytes(&cookie_state)) {
        eprintln!("WorkOS callback rejected: state parameter and cookie do not match");
        return Err(Error::Unauthenticated);
    }
    let previous_session = extract_cookie(&headers, SESSION_COOKIE)
        .filter(|v| (32..=256).contains(&v.len()))
        .map(str::to_string);

    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    let mission_learning = state.mission_learning_repository.clone();
    let presence = state.presence.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = now_seconds()?;
        let state_digest = sha256_bytes(&returned_state);
        let (consumed, pending_age) = auth_service.store.consume_auth_state(&state_digest)?;
        if !consumed {
            eprintln!("WorkOS callback rejected: state is expired or already used");
            return Err(Error::Unauthenticated);
        }
        let user = workos.exchange_code(&code)?;
        let raw_session = random_hex_token()?;
        let raw_csrf = random_hex_token()?;
        let token_digest = sha256_bytes(&raw_session);
        let csrf_digest = sha256_bytes(&raw_csrf);
        let previous_digest = previous_session.as_deref().map(sha256_bytes);
        let (parent_id, profile_id) = auth_service.store.upgrade_anonymous_to_verified_login(
            previous_digest.as_ref(),
            WORKOS_ISSUER,
            &user.id,
            &token_digest,
            &csrf_digest,
            now + SESSION_TTL_SECONDS,
            now,
        )?;
        if let Some(previous) = previous_digest.as_ref() {
            presence.revoke_session(previous);
        }
        if let Some(age) = pending_age {
            let identity = crate::game::Identity {
                parent_id,
                profile_id,
                session_id: "workos-signup".into(),
            };
            if let Err(error) = mission_learning.initialize_signup_age(&identity, age) {
                eprintln!("WorkOS signup age initialization skipped: {error:?}");
            }
        }
        let secure = auth_service.secure_cookies();
        let cookies = [
            build_cookie(
                SESSION_COOKIE,
                &raw_session,
                "/",
                "Lax",
                SESSION_TTL_SECONDS,
                secure,
            ),
            build_cookie(
                CSRF_COOKIE,
                &raw_csrf,
                "/",
                "Strict",
                SESSION_TTL_SECONDS,
                secure,
            ),
            clear_cookie(AUTH_STATE_COOKIE, "/api/v1/auth", "Lax", secure),
        ];
        redirect_response("/", &cookies)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    let raw_session = extract_cookie(&headers, SESSION_COOKIE).map(str::to_string);
    let raw_csrf = extract_cookie(&headers, CSRF_COOKIE).map(str::to_string);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let workos_enabled = auth_service.workos.is_some();
        let now = now_seconds()?;
        if let (Some(session_token), Some(csrf_token)) = (raw_session, raw_csrf)
            && (32..=256).contains(&session_token.len())
            && (32..=256).contains(&csrf_token.len())
        {
            let token_digest = sha256_bytes(&session_token);
            let csrf_digest = sha256_bytes(&csrf_token);
            if let Some(summary) = auth_service
                .store
                .lookup_session_context(&token_digest, now)?
                && constant_time_eq(&summary.csrf_digest, &csrf_digest)
            {
                let is_anonymous = summary.identity_issuer == ANONYMOUS_ISSUER;
                let mut body = json!({
                    "authenticated": true,
                    "provider": summary.identity_issuer,
                    "anonymous": is_anonymous,
                    "workosEnabled": workos_enabled,
                    "profileId": summary.profile_id,
                    "csrf": csrf_token,
                });
                if workos_enabled && is_anonymous {
                    body["loginUrl"] = Value::String("/api/v1/auth/login".into());
                }
                return json_no_store(body);
            }
        }
        let mut body = json!({
            "authenticated": false,
            "provider": Value::Null,
            "workosEnabled": workos_enabled,
        });
        if workos_enabled {
            body["loginUrl"] = Value::String("/api/v1/auth/login".into());
        }
        json_no_store(body)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

#[derive(Deserialize)]
struct AnonymousSessionRequest {
    age: Option<u8>,
}

pub(crate) async fn anonymous(
    State(state): State<AppState>,
    headers: HeaderMap,
    extensions: axum::http::Extensions,
    body: axum::body::Bytes,
) -> Result<Response, Error> {
    if body.len() > 256 {
        return Err(Error::InvalidInput);
    }
    let requested_age = if body.is_empty() {
        None
    } else {
        let parsed: AnonymousSessionRequest =
            serde_json::from_slice(&body).map_err(|_| Error::InvalidInput)?;
        if let Some(age) = parsed.age
            && !(4..=12).contains(&age)
        {
            return Err(Error::InvalidInput);
        }
        parsed.age
    };
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !allowed_configured_origin(&state.auth_service.origin)
        || origin != Some(state.auth_service.origin.as_str())
    {
        return Err(Error::Forbidden);
    }
    let client = state.permits.client_address(
        &headers,
        extensions
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|info| info.0.ip()),
    );
    if !state
        .guest_signup_limiter
        .try_acquire(client, std::time::Instant::now())
    {
        return Err(Error::RateLimited);
    }
    let previous_session = extract_cookie(&headers, SESSION_COOKIE)
        .filter(|v| (32..=256).contains(&v.len()))
        .map(str::to_string);
    let permit = state
        .auth_permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    let auth_service = state.auth_service.clone();
    let mission_learning = state.mission_learning_repository.clone();
    let presence = state.presence.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let workos_enabled = auth_service.workos.is_some();
        let now = now_seconds()?;
        let subject = format!("anon-{}", random_hex_token()?);
        let raw_session = random_hex_token()?;
        let raw_csrf = random_hex_token()?;
        let token_digest = sha256_bytes(&raw_session);
        let csrf_digest = sha256_bytes(&raw_csrf);
        let (parent_id, profile_id) = auth_service.store.complete_verified_login(
            ANONYMOUS_ISSUER,
            &subject,
            &token_digest,
            &csrf_digest,
            now + SESSION_TTL_SECONDS,
            now,
        )?;
        if let Some(age) = requested_age {
            let identity = crate::game::Identity {
                parent_id,
                profile_id: profile_id.clone(),
                session_id: "anonymous-signup".into(),
            };
            if let Err(error) = mission_learning.initialize_signup_age(&identity, age) {
                eprintln!("Anonymous signup age initialization skipped: {error:?}");
            }
        }
        if let Some(prev) = previous_session {
            let previous = sha256_bytes(&prev);
            let _ = auth_service.store.revoke_session(&previous);
            presence.revoke_session(&previous);
        }
        let secure = auth_service.secure_cookies();
        let cookies = [
            build_cookie(
                SESSION_COOKIE,
                &raw_session,
                "/",
                "Lax",
                SESSION_TTL_SECONDS,
                secure,
            ),
            build_cookie(
                CSRF_COOKIE,
                &raw_csrf,
                "/",
                "Strict",
                SESSION_TTL_SECONDS,
                secure,
            ),
        ];
        let mut payload = json!({
            "authenticated": true,
            "provider": ANONYMOUS_ISSUER,
            "anonymous": true,
            "workosEnabled": workos_enabled,
            "profileId": profile_id,
            "csrf": raw_csrf,
        });
        if workos_enabled {
            payload["loginUrl"] = Value::String("/api/v1/auth/login".into());
        }
        let mut response = json_no_store(payload)?;
        for cookie in cookies {
            let value = HeaderValue::from_str(&cookie).map_err(|_| Error::Unavailable)?;
            response.headers_mut().append(header::SET_COOKIE, value);
        }
        Ok(response)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    let presence = state.presence.clone();
    let raw_session = extract_cookie(&headers, SESSION_COOKIE).map(str::to_string);
    let submitted_csrf = headers
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let origin = headers
        .get("origin")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if !allowed_configured_origin(&auth_service.origin)
            || origin.as_deref() != Some(auth_service.origin.as_str())
        {
            return Err(Error::Forbidden);
        }
        let now = now_seconds()?;
        if let Some(session_token) = raw_session
            && (32..=256).contains(&session_token.len())
        {
            let token_digest = sha256_bytes(&session_token);
            if let Some(summary) = auth_service
                .store
                .lookup_session_context(&token_digest, now)?
            {
                let csrf = submitted_csrf
                    .as_deref()
                    .filter(|v| (32..=256).contains(&v.len()))
                    .ok_or(Error::Forbidden)?;
                if !constant_time_eq(&summary.csrf_digest, &sha256_bytes(csrf)) {
                    return Err(Error::Forbidden);
                }
                auth_service.store.revoke_session(&token_digest)?;
                presence.revoke_session(&token_digest);
            }
        }
        let secure = auth_service.secure_cookies();
        let mut response = json_no_store(json!({ "authenticated": false }))?;
        for cookie in [
            clear_cookie(SESSION_COOKIE, "/", "Lax", secure),
            clear_cookie(CSRF_COOKIE, "/", "Strict", secure),
            clear_cookie(AUTH_STATE_COOKIE, "/api/v1/auth", "Lax", secure),
        ] {
            let value = HeaderValue::from_str(&cookie).map_err(|_| Error::Unavailable)?;
            response.headers_mut().append(header::SET_COOKIE, value);
        }
        Ok(response)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateProfileRequest {
    display_name: String,
    age: u16,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RenameProfileRequest {
    display_name: String,
}

/// Storage-free checks run before a request takes a shared permit.
fn precheck_session(
    auth_service: &AuthService,
    headers: &HeaderMap,
    write: bool,
) -> Result<[u8; 32], Error> {
    if write {
        let origin = headers.get("origin").and_then(|v| v.to_str().ok());
        if !allowed_configured_origin(&auth_service.origin)
            || origin != Some(auth_service.origin.as_str())
        {
            return Err(Error::Forbidden);
        }
    }
    session_token_digest(headers).ok_or(Error::Unauthenticated)
}

fn require_authenticated_session(
    auth_service: &AuthService,
    headers: &HeaderMap,
    write: bool,
    now: u64,
) -> Result<SessionSummary, Error> {
    let token_digest = precheck_session(auth_service, headers, write)?;
    let summary = auth_service
        .store
        .lookup_session_context(&token_digest, now)?
        .ok_or(Error::Unauthenticated)?;
    if write {
        let csrf = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .filter(|v| (32..=256).contains(&v.len()))
            .ok_or(Error::Forbidden)?;
        if !constant_time_eq(&summary.csrf_digest, &sha256_bytes(csrf)) {
            return Err(Error::Forbidden);
        }
    }
    Ok(summary)
}

pub(crate) async fn list_profiles(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    precheck_session(&state.auth_service, &headers, false)?;
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = now_seconds()?;
        let summary = require_authenticated_session(&auth_service, &headers, false, now)?;
        let profiles = auth_service.store.list_profiles(&summary.parent_id)?;
        json_no_store(json!({
            "defaultProfileId": summary.profile_id,
            "profiles": profiles,
            "maxProfiles": MAX_PROFILES_PER_PARENT,
        }))
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn create_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::Json(payload): axum::Json<CreateProfileRequest>,
) -> Result<Response, Error> {
    if !(4..=12).contains(&payload.age) {
        return Err(Error::InvalidInput);
    }
    let clean_name =
        validate_display_name(&payload.display_name).map_err(|_| Error::InvalidInput)?;
    let age = payload.age as u8;
    precheck_session(&state.auth_service, &headers, true)?;
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    let mission_learning = state.mission_learning_repository.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = now_seconds()?;
        let summary = require_authenticated_session(&auth_service, &headers, true, now)?;
        let profile_id = auth_service
            .store
            .create_child_profile(&summary.parent_id, &clean_name)?;
        let identity = crate::game::Identity {
            parent_id: summary.parent_id.clone(),
            profile_id: profile_id.clone(),
            session_id: "child-profile-create".into(),
        };
        if let Err(err) = mission_learning.initialize_signup_age(&identity, age) {
            let _ = auth_service
                .store
                .rollback_child_profile(&summary.parent_id, &profile_id);
            return Err(err);
        }
        let profiles = auth_service.store.list_profiles(&summary.parent_id)?;
        let mut response = json_no_store(json!({
            "profile": {
                "id": profile_id,
                "displayName": clean_name,
                "learnerAge": age,
                "adopted": false,
            },
            "profiles": profiles,
        }))?;
        *response.status_mut() = StatusCode::CREATED;
        Ok(response)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn rename_profile(
    State(state): State<AppState>,
    axum::extract::Path(profile_id): axum::extract::Path<String>,
    headers: HeaderMap,
    axum::Json(payload): axum::Json<RenameProfileRequest>,
) -> Result<Response, Error> {
    if profile_id.len() != 36 {
        return Err(Error::InvalidInput);
    }
    let clean_name =
        validate_display_name(&payload.display_name).map_err(|_| Error::InvalidInput)?;
    precheck_session(&state.auth_service, &headers, true)?;
    let permit = state.permits.acquire().await?;
    let auth_service = state.auth_service.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = now_seconds()?;
        let summary = require_authenticated_session(&auth_service, &headers, true, now)?;
        auth_service
            .store
            .rename_child_profile(&summary.parent_id, &profile_id, &clean_name)?;
        let profiles = auth_service.store.list_profiles(&summary.parent_id)?;
        json_no_store(json!({
            "profiles": profiles,
        }))
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn now_seconds() -> Result<u64, Error> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| Error::Unavailable)
}

pub(crate) fn session_token_digest(headers: &HeaderMap) -> Option<[u8; 32]> {
    let raw = extract_cookie(headers, SESSION_COOKIE)?;
    if !(32..=256).contains(&raw.len()) {
        return None;
    }
    Some(sha256_bytes(raw))
}

fn sha256_bytes(input: &str) -> [u8; 32] {
    Sha256::digest(input.as_bytes()).into()
}

fn random_hex_token() -> Result<String, Error> {
    let mut bytes = [0u8; 32];
    let mut urandom = File::open("/dev/urandom").map_err(|_| Error::Unavailable)?;
    urandom
        .read_exact(&mut bytes)
        .map_err(|_| Error::Unavailable)?;
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

fn extract_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    let prefix = format!("{name}=");
    let matches: Vec<&str> = cookies
        .split(';')
        .filter_map(|part| part.trim().strip_prefix(&prefix))
        .collect();
    if matches.len() == 1 {
        Some(matches[0])
    } else {
        None
    }
}

fn build_cookie(
    name: &str,
    value: &str,
    path: &str,
    same_site: &str,
    max_age: u64,
    secure: bool,
) -> String {
    let mut cookie =
        format!("{name}={value}; HttpOnly; SameSite={same_site}; Path={path}; Max-Age={max_age}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn clear_cookie(name: &str, path: &str, same_site: &str, secure: bool) -> String {
    build_cookie(name, "", path, same_site, 0, secure)
}

fn redirect_response(location: &str, cookies: &[String]) -> Result<Response, Error> {
    let mut response = StatusCode::FOUND.into_response();
    response.headers_mut().insert(
        header::LOCATION,
        HeaderValue::from_str(location).map_err(|_| Error::Unavailable)?,
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for cookie in cookies {
        response.headers_mut().append(
            header::SET_COOKIE,
            HeaderValue::from_str(cookie).map_err(|_| Error::Unavailable)?,
        );
    }
    Ok(response)
}

fn json_no_store(body: Value) -> Result<Response, Error> {
    let mut response = (StatusCode::OK, Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

fn map_repo_error(error: RepositoryError) -> Error {
    match error {
        RepositoryError::Storage(_) => Error::Unavailable,
        RepositoryError::Access(err) => match err {
            crate::identity::Error::Unauthenticated => Error::Unauthenticated,
            crate::identity::Error::Forbidden | crate::identity::Error::Deleted => Error::Forbidden,
            crate::identity::Error::InvalidInput => Error::InvalidInput,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, http::Request, routing::post};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use tower::ServiceExt;

    type StoredAuthState = (u64, bool, Option<u8>);

    #[derive(Default)]
    struct MemoryAuthStore {
        states: Mutex<HashMap<[u8; 32], StoredAuthState>>,
        parents: Mutex<HashMap<(String, String), (String, String)>>,
        profiles: Mutex<HashMap<String, Vec<ChildProfile>>>,
        sessions: Mutex<HashMap<[u8; 32], (SessionSummary, bool)>>,
        counter: Mutex<u64>,
    }

    impl AuthStore for MemoryAuthStore {
        fn create_auth_state(
            &self,
            state_digest: &[u8; 32],
            expires_at: u64,
            pending_age: Option<u8>,
        ) -> Result<(), Error> {
            self.states
                .lock()
                .unwrap()
                .insert(*state_digest, (expires_at, false, pending_age));
            Ok(())
        }

        fn consume_auth_state(&self, state_digest: &[u8; 32]) -> Result<(bool, Option<u8>), Error> {
            let now = now_seconds()?;
            let mut states = self.states.lock().unwrap();
            if let Some((expires_at, consumed, pending_age)) = states.get_mut(state_digest)
                && !*consumed
                && *expires_at > now
            {
                *consumed = true;
                return Ok((true, *pending_age));
            }
            Ok((false, None))
        }

        fn complete_verified_login(
            &self,
            issuer: &str,
            subject: &str,
            token_digest: &[u8; 32],
            csrf_digest: &[u8; 32],
            expires_at: u64,
            _reauthenticated_at: u64,
        ) -> Result<(String, String), Error> {
            let mut parents = self.parents.lock().unwrap();
            let key = (issuer.to_string(), subject.to_string());
            let (parent_id, profile_id) = parents
                .entry(key)
                .or_insert_with(|| {
                    let mut n = self.counter.lock().unwrap();
                    *n += 1;
                    (
                        format!("00000000-0000-0000-0000-{:012}", *n),
                        format!("10000000-0000-0000-0000-{:012}", *n),
                    )
                })
                .clone();
            self.profiles
                .lock()
                .unwrap()
                .entry(parent_id.clone())
                .or_insert_with(|| {
                    vec![ChildProfile {
                        id: profile_id.clone(),
                        display_name: None,
                        learner_age: None,
                        adopted: false,
                    }]
                });
            self.sessions.lock().unwrap().insert(
                *token_digest,
                (
                    SessionSummary {
                        parent_id: parent_id.clone(),
                        profile_id: profile_id.clone(),
                        csrf_digest: *csrf_digest,
                        expires_at,
                        identity_issuer: issuer.to_string(),
                    },
                    false,
                ),
            );
            Ok((parent_id, profile_id))
        }

        fn upgrade_anonymous_to_verified_login(
            &self,
            previous_token_digest: Option<&[u8; 32]>,
            issuer: &str,
            subject: &str,
            token_digest: &[u8; 32],
            csrf_digest: &[u8; 32],
            expires_at: u64,
            reauthenticated_at: u64,
        ) -> Result<(String, String), Error> {
            let now = now_seconds()?;
            let key = (issuer.to_string(), subject.to_string());
            let mut parents = self.parents.lock().unwrap();
            let existing = parents.get(&key).cloned();
            let anon_upgrade = if existing.is_none() {
                previous_token_digest.and_then(|prev| {
                    let sessions = self.sessions.lock().unwrap();
                    sessions.get(prev).and_then(|(summary, revoked)| {
                        if !*revoked
                            && now < summary.expires_at
                            && summary.identity_issuer == ANONYMOUS_ISSUER
                        {
                            Some((summary.parent_id.clone(), summary.profile_id.clone()))
                        } else {
                            None
                        }
                    })
                })
            } else {
                None
            };

            if let Some((parent_id, profile_id)) = anon_upgrade {
                parents
                    .retain(|(iss, _), (pid, _)| !(iss == ANONYMOUS_ISSUER && pid == &parent_id));
                parents.insert(key, (parent_id.clone(), profile_id.clone()));
                drop(parents);
                let mut sessions = self.sessions.lock().unwrap();
                if let Some(prev) = previous_token_digest
                    && let Some((_, revoked)) = sessions.get_mut(prev)
                {
                    *revoked = true;
                }
                sessions.insert(
                    *token_digest,
                    (
                        SessionSummary {
                            parent_id: parent_id.clone(),
                            profile_id: profile_id.clone(),
                            csrf_digest: *csrf_digest,
                            expires_at,
                            identity_issuer: issuer.to_string(),
                        },
                        false,
                    ),
                );
                return Ok((parent_id, profile_id));
            }
            drop(parents);
            if let Some(prev) = previous_token_digest {
                let _ = self.revoke_session(prev);
            }
            self.complete_verified_login(
                issuer,
                subject,
                token_digest,
                csrf_digest,
                expires_at,
                reauthenticated_at,
            )
        }

        fn lookup_session_context(
            &self,
            token_digest: &[u8; 32],
            now: u64,
        ) -> Result<Option<SessionSummary>, Error> {
            let sessions = self.sessions.lock().unwrap();
            if let Some((summary, revoked)) = sessions.get(token_digest)
                && !*revoked
                && now < summary.expires_at
            {
                return Ok(Some(summary.clone()));
            }
            Ok(None)
        }

        fn revoke_session(&self, token_digest: &[u8; 32]) -> Result<(), Error> {
            if let Some((_, revoked)) = self.sessions.lock().unwrap().get_mut(token_digest) {
                *revoked = true;
            }
            Ok(())
        }

        fn list_profiles(&self, parent_id: &str) -> Result<Vec<ChildProfile>, Error> {
            Ok(self
                .profiles
                .lock()
                .unwrap()
                .get(parent_id)
                .cloned()
                .unwrap_or_default())
        }

        fn create_child_profile(
            &self,
            parent_id: &str,
            display_name: &str,
        ) -> Result<String, Error> {
            let clean = validate_display_name(display_name).map_err(|_| Error::InvalidInput)?;
            let mut map = self.profiles.lock().unwrap();
            let list = map.entry(parent_id.to_string()).or_default();
            if list.len() >= MAX_PROFILES_PER_PARENT {
                return Err(Error::InvalidInput);
            }
            let mut n = self.counter.lock().unwrap();
            *n += 1;
            let id = format!("10000000-0000-0000-0000-{:012}", *n);
            list.push(ChildProfile {
                id: id.clone(),
                display_name: Some(clean),
                learner_age: None,
                adopted: false,
            });
            Ok(id)
        }

        fn rename_child_profile(
            &self,
            parent_id: &str,
            profile_id: &str,
            display_name: &str,
        ) -> Result<(), Error> {
            let clean = validate_display_name(display_name).map_err(|_| Error::InvalidInput)?;
            let mut map = self.profiles.lock().unwrap();
            let Some(list) = map.get_mut(parent_id) else {
                return Err(Error::Forbidden);
            };
            let Some(profile) = list.iter_mut().find(|p| p.id == profile_id) else {
                return Err(Error::Forbidden);
            };
            profile.display_name = Some(clean);
            Ok(())
        }

        fn rollback_child_profile(&self, parent_id: &str, profile_id: &str) -> Result<(), Error> {
            let mut map = self.profiles.lock().unwrap();
            if let Some(list) = map.get_mut(parent_id) {
                list.retain(|p| p.id != profile_id);
            }
            Ok(())
        }
    }

    fn parse_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
        let prefix = format!("{name}=");
        for header_val in headers.get_all(header::SET_COOKIE) {
            if let Ok(raw) = header_val.to_str()
                && let Some(rest) = raw.strip_prefix(&prefix)
            {
                return Some(rest.split(';').next().unwrap_or("").to_string());
            }
        }
        None
    }

    #[test]
    fn workos_config_redacts_api_key_and_builds_authorize_url() {
        let config = WorkOsConfig::new(
            "sk_test_super_secret".into(),
            "client_01TEST".into(),
            "https://game.example/api/v1/auth/callback".into(),
            "https://api.workos.com".into(),
            "authkit".into(),
        )
        .unwrap();
        let debug = format!("{config:?}");
        assert!(!debug.contains("sk_test_super_secret"));
        assert!(debug.contains("<redacted>"));
        let url = config.authorize_url("abc123state", None);
        assert!(url.starts_with("https://api.workos.com/user_management/authorize?"));
        assert!(url.contains("client_id=client_01TEST"));
        assert!(url.contains("state=abc123state"));
        assert!(url.contains("provider=authkit"));
        assert!(!url.contains("screen_hint="));
        assert!(
            url.contains("redirect_uri=https%3A%2F%2Fgame.example%2Fapi%2Fv1%2Fauth%2Fcallback")
        );
        let signup_url = config.authorize_url("abc123state", Some("sign-up"));
        assert!(signup_url.contains("screen_hint=sign-up"));
    }

    #[derive(Default)]
    struct RecordingLearningRepo {
        ages: Mutex<HashMap<String, u8>>,
    }

    impl crate::mission_learning::repository::Repository for RecordingLearningRepo {
        fn read(&self, _: &crate::game::Identity) -> Result<Value, Error> {
            Err(Error::Unavailable)
        }
        fn execute(&self, _: &crate::game::Identity, _: &Value) -> Result<Value, Error> {
            Err(Error::Unavailable)
        }
        fn initialize_signup_age(
            &self,
            identity: &crate::game::Identity,
            age: u8,
        ) -> Result<(), Error> {
            self.ages
                .lock()
                .unwrap()
                .entry(identity.profile_id.clone())
                .or_insert(age);
            Ok(())
        }
    }

    #[tokio::test]
    async fn workos_signup_captures_age_and_rejects_invalid_query_params() {
        let mock_workos = Router::new().route(
            "/user_management/authenticate",
            post(|Json(_body): Json<Value>| async move {
                (
                    StatusCode::OK,
                    Json(json!({ "user": { "id": "user_01NEW_SIGNUP" } })),
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, mock_workos).await;
        });

        let origin = "http://127.0.0.1:5173".to_string();
        let learning_repo = Arc::new(RecordingLearningRepo::default());
        let mut state = AppState::development(None, origin.clone()).unwrap();
        state.mission_learning_repository = learning_repo.clone();
        state.auth_service = AuthService {
            workos: Some(
                WorkOsConfig::new(
                    "sk_test_secret".into(),
                    "client_01TEST".into(),
                    format!("{origin}/api/v1/auth/callback"),
                    format!("http://{mock_addr}"),
                    "authkit".into(),
                )
                .unwrap(),
            ),
            store: Arc::new(MemoryAuthStore::default()),
            origin: origin.clone(),
        };
        let app = crate::game::http::router(state);

        // Invalid ages, screen_hint, or age without sign-up fail closed with 400
        for bad in [
            "/api/v1/auth/login?age=3",
            "/api/v1/auth/login?age=13",
            "/api/v1/auth/login?screen_hint=admin",
            "/api/v1/auth/login?age=9",
            "/api/v1/auth/login?screen_hint=sign-in&age=9",
        ] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(bad).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::BAD_REQUEST, "for {bad}");
        }

        // Cross-site or unverified-origin signup age requests fail closed with 403
        for cross in [
            Request::builder()
                .uri("/api/v1/auth/login?screen_hint=sign-up&age=12")
                .header("sec-fetch-site", "cross-site")
                .body(Body::empty())
                .unwrap(),
            Request::builder()
                .uri("/api/v1/auth/login?screen_hint=sign-up&age=12")
                .header(header::REFERER, "https://evil.example/start")
                .body(Body::empty())
                .unwrap(),
            Request::builder()
                .uri("/api/v1/auth/login?screen_hint=sign-up&age=12")
                .body(Body::empty())
                .unwrap(),
        ] {
            let res = app.clone().oneshot(cross).await.unwrap();
            assert_eq!(res.status(), StatusCode::FORBIDDEN);
        }

        // Valid same-origin signup with age=9 passes screen_hint=sign-up and stores pending_age
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/login?screen_hint=sign-up&age=9")
                    .header("sec-fetch-site", "same-origin")
                    .header(header::REFERER, format!("{origin}/"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        let location = res.headers()[header::LOCATION].to_str().unwrap();
        assert!(location.contains("screen_hint=sign-up"));
        let auth_state = parse_cookie_value(res.headers(), AUTH_STATE_COOKIE).unwrap();

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid_code&state={auth_state}"
                    ))
                    .header(header::COOKIE, format!("{AUTH_STATE_COOKIE}={auth_state}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        {
            let ages = learning_repo.ages.lock().unwrap();
            assert_eq!(ages.values().copied().collect::<Vec<_>>(), vec![9]);
        }

        // Multi-child profile management: list, create with age, rename, and CSRF/validation guards
        let session_cookie = parse_cookie_value(res.headers(), SESSION_COOKIE).unwrap();
        let csrf_cookie = parse_cookie_value(res.headers(), CSRF_COOKIE).unwrap();
        let cookie_header =
            format!("{SESSION_COOKIE}={session_cookie}; {CSRF_COOKIE}={csrf_cookie}");

        let list_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/profiles")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);
        let list_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(list_res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(list_body["profiles"].as_array().unwrap().len(), 1);
        let first_profile_id = list_body["defaultProfileId"].as_str().unwrap().to_string();

        // Missing CSRF or wrong origin fails closed with 403
        let bad_csrf = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/profiles")
                    .header(header::COOKIE, &cookie_header)
                    .header("origin", &origin)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"displayName":"Mia","age":6}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_csrf.status(), StatusCode::FORBIDDEN);

        // Create second child profile with age 6
        let create_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/profiles")
                    .header(header::COOKIE, &cookie_header)
                    .header("origin", &origin)
                    .header("x-csrf-token", &csrf_cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"displayName":"Mia","age":6}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_res.status(), StatusCode::CREATED);
        let create_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(create_res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        let second_id = create_body["profile"]["id"].as_str().unwrap().to_string();
        assert_eq!(create_body["profile"]["displayName"], "Mia");
        assert_eq!(create_body["profile"]["learnerAge"], 6);
        assert_eq!(create_body["profiles"].as_array().unwrap().len(), 2);
        assert_eq!(learning_repo.ages.lock().unwrap().get(&second_id), Some(&6));

        // Rename first child profile
        let rename_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/v1/auth/profiles/{first_profile_id}"))
                    .header(header::COOKIE, &cookie_header)
                    .header("origin", &origin)
                    .header("x-csrf-token", &csrf_cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"displayName":"Leo"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rename_res.status(), StatusCode::OK);
        let rename_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(rename_res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(rename_body["profiles"][0]["displayName"], "Leo");

        server.abort();
    }

    #[tokio::test]
    async fn workos_login_callback_session_logout_and_replay_rejection() {
        let mock_workos = Router::new().route(
            "/user_management/authenticate",
            post(|Json(body): Json<Value>| async move {
                if body["grant_type"] == "authorization_code"
                    && body["client_id"] == "client_01TEST"
                    && body["client_secret"] == "sk_test_secret"
                    && body["code"] == "valid_workos_code"
                {
                    (
                        StatusCode::OK,
                        Json(json!({ "user": { "id": "user_01ALICE" } })),
                    )
                } else {
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({ "error": "invalid_grant" })),
                    )
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, mock_workos).await;
        });

        let origin = "http://127.0.0.1:5173".to_string();
        let mut state = AppState::development(None, origin.clone()).unwrap();
        state.auth_service = AuthService {
            workos: Some(
                WorkOsConfig::new(
                    "sk_test_secret".into(),
                    "client_01TEST".into(),
                    format!("{origin}/api/v1/auth/callback"),
                    format!("http://{mock_addr}"),
                    "authkit".into(),
                )
                .unwrap(),
            ),
            store: Arc::new(MemoryAuthStore::default()),
            origin: origin.clone(),
        };
        let app = crate::game::http::router(state);

        // 1. Unauthenticated session check reports workosEnabled + loginUrl
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["authenticated"], false);
        assert_eq!(body["workosEnabled"], true);
        assert_eq!(body["loginUrl"], "/api/v1/auth/login");

        // 2. Login redirects to WorkOS authorize URL and sets HttpOnly state cookie
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        let location = res
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(location.starts_with(&format!("http://{mock_addr}/user_management/authorize?")));
        let auth_state = parse_cookie_value(res.headers(), AUTH_STATE_COOKIE).unwrap();
        assert_eq!(auth_state.len(), 64);
        assert!(location.contains(&format!("state={auth_state}")));

        // 3. Mismatched state cookie is rejected
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid_workos_code&state={auth_state}"
                    ))
                    .header(header::COOKIE, format!("{AUTH_STATE_COOKIE}=wrong_state"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 4. Valid callback exchanges code, creates session, sets cookies, redirects to /
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid_workos_code&state={auth_state}"
                    ))
                    .header(header::COOKIE, format!("{AUTH_STATE_COOKIE}={auth_state}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/");
        let session_cookie = parse_cookie_value(res.headers(), SESSION_COOKIE).unwrap();
        let csrf_cookie = parse_cookie_value(res.headers(), CSRF_COOKIE).unwrap();
        assert_eq!(session_cookie.len(), 64);
        assert_eq!(csrf_cookie.len(), 64);

        // 5. Replaying the same state fails closed
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid_workos_code&state={auth_state}"
                    ))
                    .header(header::COOKIE, format!("{AUTH_STATE_COOKIE}={auth_state}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 6. Session endpoint returns authenticated profile + CSRF token
        let cookie_header =
            format!("{SESSION_COOKIE}={session_cookie}; {CSRF_COOKIE}={csrf_cookie}");
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["authenticated"], true);
        assert_eq!(body["provider"], "workos");
        assert_eq!(body["csrf"], csrf_cookie);
        assert!(body["profileId"].as_str().unwrap().len() == 36);

        // 6b. Re-signing in while holding an active session revokes the previous session
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let auth_state_2 = parse_cookie_value(res.headers(), AUTH_STATE_COOKIE).unwrap();
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid_workos_code&state={auth_state_2}"
                    ))
                    .header(
                        header::COOKIE,
                        format!(
                            "{AUTH_STATE_COOKIE}={auth_state_2}; {SESSION_COOKIE}={session_cookie}"
                        ),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        let session_cookie_2 = parse_cookie_value(res.headers(), SESSION_COOKIE).unwrap();
        let csrf_cookie_2 = parse_cookie_value(res.headers(), CSRF_COOKIE).unwrap();

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let old_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(old_body["authenticated"], false);

        let cookie_header =
            format!("{SESSION_COOKIE}={session_cookie_2}; {CSRF_COOKIE}={csrf_cookie_2}");
        let csrf_cookie = csrf_cookie_2;

        // 7. Logout rejects wrong origin (even without cookies) or wrong CSRF
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header("origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        assert!(res.headers().get(header::SET_COOKIE).is_none());

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header(header::COOKIE, &cookie_header)
                    .header("origin", "https://evil.example")
                    .header("x-csrf-token", &csrf_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // 8. Logout with valid origin + CSRF revokes session and clears cookies
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header(header::COOKIE, &cookie_header)
                    .header("origin", &origin)
                    .header("x-csrf-token", &csrf_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 9. Subsequent session check with revoked cookie is unauthenticated
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["authenticated"], false);

        server.abort();
    }

    #[tokio::test]
    async fn anonymous_session_creation_is_rate_limited_per_forwarded_client() {
        let origin = "http://127.0.0.1:5173".to_string();
        let mut state = AppState::development(None, origin.clone()).unwrap();
        state.auth_service = AuthService {
            workos: None,
            store: Arc::new(MemoryAuthStore::default()),
            origin: origin.clone(),
        };
        state.guest_signup_limiter = Arc::new(
            crate::identity::rate_limit::GuestSignupLimiter::new(2, Duration::from_secs(3600), 100),
        );
        state.permits = crate::admission::Admission::new(crate::admission::Limits::default(), true);
        let app = crate::game::http::router(state);
        let request = |forwarded: &str| {
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/anonymous")
                .header("origin", &origin)
                .header("x-forwarded-for", forwarded)
                .body(Body::empty())
                .unwrap()
        };
        for _ in 0..2 {
            let res = app.clone().oneshot(request("198.51.100.20")).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
        }
        // A spoofed left-most entry does not change the CloudFront-appended client.
        let res = app
            .clone()
            .oneshot(request("203.0.113.1, 198.51.100.20"))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        let res = app.clone().oneshot(request("198.51.100.21")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn replacing_an_anonymous_session_evicts_its_meadow_sockets() {
        let origin = "http://127.0.0.1:5173".to_string();
        let mut state = AppState::development(None, origin.clone()).unwrap();
        state.auth_service = AuthService {
            workos: None,
            store: Arc::new(MemoryAuthStore::default()),
            origin: origin.clone(),
        };
        let hub = state.presence.clone();
        let app = crate::game::http::router(state);
        let create = |cookie: Option<String>| {
            let mut builder = Request::builder()
                .method("POST")
                .uri("/api/v1/auth/anonymous")
                .header("origin", &origin);
            if let Some(cookie) = cookie {
                builder = builder.header(header::COOKIE, cookie);
            }
            builder.body(Body::empty()).unwrap()
        };

        let res = app.clone().oneshot(create(None)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let session = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .find_map(|v| {
                v.to_str()
                    .unwrap()
                    .strip_prefix("wonderwilds_session=")
                    .map(|rest| rest.split(';').next().unwrap().to_string())
            })
            .unwrap();
        let mut socket = hub
            .join_with_session(
                "household-anon",
                crate::club::presence::MEADOW_ROOM,
                "profile-anon",
                "Rowan",
                None,
                Some(sha256_bytes(&session)),
            )
            .unwrap();

        let res = app
            .oneshot(create(Some(format!("{SESSION_COOKIE}={session}"))))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(socket.receiver.recv().await.is_none());
    }

    #[tokio::test]
    async fn anonymous_session_creation_enforces_origin_and_age_and_upgrades_in_place() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_addr = listener.local_addr().unwrap();
        let mock_workos = Router::new().route(
            "/user_management/authenticate",
            post(|Json(payload): Json<Value>| async move {
                let code = payload["code"].as_str().unwrap_or("");
                if code == "valid-code-upgrade" || code == "valid-code-existing" {
                    (
                        StatusCode::OK,
                        Json(json!({ "user": { "id": "user_01UPGRADED" } })),
                    )
                } else {
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({ "error": "invalid" })),
                    )
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, mock_workos).await.unwrap();
        });

        let origin = "http://127.0.0.1:5173".to_string();
        let workos = WorkOsConfig::new(
            "sk_test_secret".into(),
            "client_test_123".into(),
            format!("{origin}/api/v1/auth/callback"),
            format!("http://{mock_addr}"),
            "authkit".into(),
        )
        .unwrap();
        let mut state = AppState::development(None, origin.clone()).unwrap();
        state.auth_service = AuthService {
            workos: Some(workos),
            store: Arc::new(MemoryAuthStore::default()),
            origin: origin.clone(),
        };
        let hub = state.presence.clone();
        let app = crate::game::http::router(state);

        // 1. Missing or cross-site Origin is rejected
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/anonymous")
                    .header("origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // 2. Out-of-range age is rejected
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/anonymous")
                    .header("origin", &origin)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"age":15}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);

        // 3. Valid anonymous session creation returns cookies and anonymous provider
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/anonymous")
                    .header("origin", &origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let anon_cookies: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        let anon_session = anon_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_session="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let anon_csrf = anon_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_csrf="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let anon_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(anon_body["authenticated"], true);
        assert_eq!(anon_body["provider"], ANONYMOUS_ISSUER);
        assert_eq!(anon_body["anonymous"], true);
        assert_eq!(anon_body["loginUrl"], "/api/v1/auth/login");
        let anon_profile_id = anon_body["profileId"].as_str().unwrap().to_string();

        // 4. GET /api/v1/auth/session reports anonymous provider + loginUrl
        let anon_cookie_header =
            format!("{SESSION_COOKIE}={anon_session}; {CSRF_COOKIE}={anon_csrf}");
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &anon_cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let session_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(session_body["authenticated"], true);
        assert_eq!(session_body["provider"], ANONYMOUS_ISSUER);
        assert_eq!(session_body["anonymous"], true);
        assert_eq!(session_body["profileId"], anon_profile_id);
        assert_eq!(session_body["loginUrl"], "/api/v1/auth/login");

        // 5. Completing WorkOS callback while holding the anonymous session upgrades in place
        let mut anon_socket = hub
            .join_with_session(
                "household-upgrade",
                crate::club::presence::MEADOW_ROOM,
                "profile-upgrade",
                "Rowan",
                None,
                Some(sha256_bytes(&anon_session)),
            )
            .unwrap();
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/login?screen_hint=sign-up&age=8")
                    .header("sec-fetch-site", "same-origin")
                    .header(header::REFERER, format!("{origin}/"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        let location = res
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let state_param = location
            .split("state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string();
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid-code-upgrade&state={state_param}"
                    ))
                    .header(
                        header::COOKIE,
                        format!("{AUTH_STATE_COOKIE}={state_param}; {anon_cookie_header}"),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        // The replaced anonymous session's Meadow socket is evicted at once.
        assert!(anon_socket.receiver.recv().await.is_none());
        let upgraded_cookies: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        let workos_session = upgraded_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_session="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let workos_csrf = upgraded_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_csrf="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // Upgraded session has provider="workos" and the EXACT SAME profileId
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(
                        header::COOKIE,
                        format!("{SESSION_COOKIE}={workos_session}; {CSRF_COOKIE}={workos_csrf}"),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let upgraded_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(upgraded_body["authenticated"], true);
        assert_eq!(upgraded_body["provider"], WORKOS_ISSUER);
        assert_eq!(upgraded_body["anonymous"], false);
        assert_eq!(upgraded_body["profileId"], anon_profile_id);

        // Old anonymous cookie was revoked during upgrade
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &anon_cookie_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let old_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(old_body["authenticated"], false);

        // 6. A second anonymous visitor signing into the ALREADY-EXISTING WorkOS account
        //    switches cleanly to the existing WorkOS profileId
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/anonymous")
                    .header("origin", &origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let anon2_cookies: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        let anon2_session = anon2_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_session="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let anon2_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_ne!(anon2_body["profileId"], anon_profile_id);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/login?screen_hint=sign-in")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let state2 = res
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .split("state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string();
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/auth/callback?code=valid-code-existing&state={state2}"
                    ))
                    .header(
                        header::COOKIE,
                        format!("{AUTH_STATE_COOKIE}={state2}; {SESSION_COOKIE}={anon2_session}"),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        let switched_cookies: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        let sw_session = switched_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_session="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let sw_csrf = switched_cookies
            .iter()
            .find_map(|c| c.strip_prefix("wonderwilds_csrf="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/session")
                    .header(
                        header::COOKIE,
                        format!("{SESSION_COOKIE}={sw_session}; {CSRF_COOKIE}={sw_csrf}"),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let sw_body: Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), 1024 * 64)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(sw_body["authenticated"], true);
        assert_eq!(sw_body["provider"], WORKOS_ISSUER);
        assert_eq!(sw_body["profileId"], anon_profile_id);

        server.abort();
    }
}
