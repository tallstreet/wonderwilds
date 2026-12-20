//! HTTP boundary. No login, test-session or provider bypass route is exposed.
use super::{
    repository::{PostgresRepository, Repository},
    *,
};
use crate::identity::{
    self,
    postgres::{PostgresIdentity, RepositoryError},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State as App},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub trait Authenticator: Send + Sync {
    fn authenticate(&self, headers: &HeaderMap, write: bool, now: u64) -> Result<Identity, Error>;
    /// Cheap, storage-free rejection of malformed credentials, run before a
    /// request takes a shared permit.
    fn precheck(&self, _headers: &HeaderMap, _write: bool) -> Result<(), Error> {
        Ok(())
    }
}
struct DatabaseAuth {
    connection: String,
    origin: String,
}
struct Credentials<'a> {
    token: &'a str,
    profile: &'a str,
    csrf: Option<[u8; 32]>,
}
fn parse_credentials(headers: &HeaderMap, write: bool) -> Result<Credentials<'_>, Error> {
    let cookies = headers
        .get("cookie")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::Unauthenticated)?;
    let tokens: Vec<_> = cookies
        .split(';')
        .filter_map(|part| part.trim().strip_prefix("wonderwilds_session="))
        .collect();
    if tokens.len() != 1 || tokens[0].len() < 32 || tokens[0].len() > 256 {
        return Err(Error::Unauthenticated);
    }
    let profile = headers
        .get("x-wonderwilds-profile")
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() == 36)
        .ok_or(Error::Forbidden)?;
    let csrf = if write {
        let raw = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .filter(|v| v.len() >= 32 && v.len() <= 256)
            .ok_or(Error::Forbidden)?;
        Some(<[u8; 32]>::from(Sha256::digest(raw.as_bytes())))
    } else {
        None
    };
    Ok(Credentials {
        token: tokens[0],
        profile,
        csrf,
    })
}
impl Authenticator for DatabaseAuth {
    fn precheck(&self, headers: &HeaderMap, write: bool) -> Result<(), Error> {
        parse_credentials(headers, write).map(|_| ())
    }
    fn authenticate(&self, headers: &HeaderMap, write: bool, now: u64) -> Result<Identity, Error> {
        let Credentials {
            token: raw_token,
            profile,
            csrf,
        } = parse_credentials(headers, write)?;
        let token: [u8; 32] = Sha256::digest(raw_token.as_bytes()).into();
        let origin = headers.get("origin").and_then(|v| v.to_str().ok());
        let client = crate::db::connect(&self.connection).map_err(|_| Error::Unavailable)?;
        let verified = PostgresIdentity::new(client)
            .authenticate_context(&token, csrf.as_ref(), origin, &self.origin, profile, now)
            .map_err(|error| match error {
                RepositoryError::Storage(_) => Error::Unavailable,
                RepositoryError::Access(error) => match error {
                    identity::Error::Unauthenticated => Error::Unauthenticated,
                    identity::Error::Forbidden | identity::Error::Deleted => Error::Forbidden,
                    identity::Error::InvalidInput => Error::InvalidInput,
                },
            })?;
        Ok(Identity {
            parent_id: verified.parent_id,
            profile_id: verified.profile_id,
            session_id: format!("session-{}", digest_id(raw_token)),
        })
    }
}
struct DisabledAuth;
impl Authenticator for DisabledAuth {
    fn authenticate(&self, _: &HeaderMap, _: bool, _: u64) -> Result<Identity, Error> {
        Err(Error::Unauthenticated)
    }
}
struct DisabledRepository;
impl Repository for DisabledRepository {
    fn read(&self, _: &Identity) -> Result<Aggregate, Error> {
        Err(Error::Unavailable)
    }
    fn execute(&self, _: &Identity, _: &Value, _: u64) -> Result<Value, Error> {
        Err(Error::Unavailable)
    }
}
struct DisabledStoryRepository;
impl crate::story::repository::Repository for DisabledStoryRepository {
    fn read(&self, _: &Identity) -> Result<Value, Error> {
        Err(Error::Unavailable)
    }
    fn execute(&self, _: &Identity, _: &Value) -> Result<Value, Error> {
        Err(Error::Unavailable)
    }
}
struct DisabledMissionLearningRepository;
impl crate::mission_learning::repository::Repository for DisabledMissionLearningRepository {
    fn readiness(&self) -> Result<(), Error> {
        Err(Error::Unavailable)
    }
    fn read(&self, _: &Identity) -> Result<Value, Error> {
        Err(Error::Unavailable)
    }
    fn execute(&self, _: &Identity, _: &Value) -> Result<Value, Error> {
        Err(Error::Unavailable)
    }
}
#[derive(Clone)]
pub struct AppState {
    pub(crate) paired_repository: crate::paired::repository::Repository,
    pub(crate) campaign_repository: crate::campaign::repository::Repository,
    pub(crate) club_repository: crate::club::repository::Repository,
    pub(crate) presence: crate::club::presence::PresenceHub,
    pub(crate) auth_service: crate::identity::workos::AuthService,
    repository: Arc<dyn Repository>,
    pub(crate) auth: Arc<dyn Authenticator>,
    pub(crate) story_provider:
        Option<Arc<dyn wonderwilds_director::story::SceneProvider + Send + Sync>>,
    pub(crate) story_explorer: Option<Arc<dyn crate::story::generation::ExplorationProvider>>,
    pub(crate) story_planner: Option<Arc<dyn crate::story::planning::PlanProvider>>,
    pub(crate) story_repository: Arc<dyn crate::story::repository::Repository>,
    pub(crate) mission_learning_repository:
        Arc<dyn crate::mission_learning::repository::Repository>,
    content: Content,
    pub(crate) permits: crate::admission::Admission,
    /// Separate pool so unauthenticated guest sign-up cannot starve game routes.
    pub(crate) auth_permits: Arc<tokio::sync::Semaphore>,
    pub(crate) guest_signup_limiter: Arc<crate::identity::rate_limit::GuestSignupLimiter>,
    configured: bool,
}
impl AppState {
    /// `WONDERWILDS_TRUST_FORWARDED_FOR=1` keys per-client limits on the last
    /// `X-Forwarded-For` entry; set it only behind CloudFront or another proxy
    /// that appends the viewer address.
    pub fn with_admission_from_env(mut self) -> Result<Self, &'static str> {
        let trust = match std::env::var("WONDERWILDS_TRUST_FORWARDED_FOR")
            .ok()
            .as_deref()
            .map(str::trim)
        {
            None | Some("" | "0" | "false") => false,
            Some("1" | "true") => true,
            Some(_) => return Err("Invalid WONDERWILDS_TRUST_FORWARDED_FOR"),
        };
        self.permits = crate::admission::Admission::new(crate::admission::Limits::default(), trust);
        Ok(self)
    }
    /// Credentials select generation for all story providers; keys stay backend-only.
    pub fn with_modal_story(mut self) -> Result<Self, &'static str> {
        self.story_provider =
            crate::story::modal::ModalSceneProvider::from_env()?.map(|provider| {
                Arc::new(provider)
                    as Arc<dyn wonderwilds_director::story::SceneProvider + Send + Sync>
            });
        self.story_explorer = crate::story::modal::ModalSceneProvider::explorer_from_env()?
            .map(|p| Arc::new(p) as Arc<dyn crate::story::generation::ExplorationProvider>);
        self.story_planner = crate::story::modal::ModalSceneProvider::planner_from_env()?
            .map(|p| Arc::new(p) as Arc<dyn crate::story::planning::PlanProvider>);
        if self.story_explorer.is_some() {
            eprintln!("Generated neighbourhood stories enabled for development arrivals");
        }
        if self.story_planner.is_some() {
            eprintln!("Modal mission planning enabled for new story acceptances");
        }
        if self.story_provider.is_some() {
            eprintln!("Modal story generation enabled for development scene reads");
        }
        Ok(self)
    }

    /// Enables WorkOS AuthKit login when `WORKOS_API_KEY` and `WORKOS_CLIENT_ID`
    /// are configured; otherwise auth login routes remain closed (503).
    pub fn with_workos_from_env(mut self) -> Result<Self, &'static str> {
        self.auth_service.workos =
            crate::identity::workos::WorkOsConfig::from_env(&self.auth_service.origin)?;
        if self.auth_service.workos.is_some() {
            eprintln!("WorkOS AuthKit authentication enabled");
        }
        Ok(self)
    }

    /// Periodically deletes expired sessions and abandoned guest households.
    pub fn spawn_auth_retention(&self) {
        if !self.configured {
            return;
        }
        let store = self.auth_service.store.clone();
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(crate::identity::workos::AUTH_RETENTION_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                let store = store.clone();
                let result = tokio::task::spawn_blocking(move || {
                    crate::identity::workos::run_auth_retention(store.as_ref())
                })
                .await;
                match result {
                    Ok(Ok(purged)) if purged.is_empty() => {}
                    Ok(Ok(purged)) => eprintln!("Auth retention purged {purged}"),
                    Ok(Err(error)) => eprintln!("Auth retention failed: {error:?}"),
                    Err(_) => eprintln!("Auth retention task panicked"),
                }
            }
        });
    }

    pub fn workos_enabled(&self) -> bool {
        self.auth_service.workos.is_some()
    }

    /// Enables Amazon SNS publishing for Meadow presence join events when
    /// `WONDERWILDS_PRESENCE_SNS_TOPIC_ARN` is configured.
    pub async fn with_presence_sns_from_env(mut self) -> Result<Self, String> {
        if let Some(publisher) = crate::club::sns::AwsSnsPublisher::from_env().await? {
            eprintln!(
                "Meadow presence SNS publishing enabled for {}",
                publisher.topic_arn()
            );
            self.presence = crate::club::presence::PresenceHub::with_publisher(Arc::new(publisher));
        }
        Ok(self)
    }

    /// Development server supports private Unix-socket PostgreSQL only. A
    /// production adapter must configure verified DB TLS and an identity issuer.
    pub fn development(connection: Option<String>, origin: String) -> Result<Self, Error> {
        // Compile public contracts and immutable content before any profile lock.
        // Cold browser boot requests arrive together; schema compilation must
        // never consume their bounded database lock wait.
        for contract in [
            "PairedCommand",
            "PairedSnapshot",
            "HouseholdProfilesSnapshot",
            "CampaignCommand",
            "CampaignSnapshot",
            "ClubCommand",
            "ClubSnapshot",
            "GameCommand",
            "GameSnapshot",
            "StoryCommand",
            "StorySnapshot",
            "StoryMissionPlan",
            "StoryScene",
            "StorySceneInput",
            "MissionLearningCommand",
            "MissionLearningSnapshot",
            "MissionActivity",
            "MissionLearningAnswer",
            "LearningEvidence",
            "Answer",
            "EncounterInstance",
        ] {
            wonderwilds_contracts::prepare(contract).map_err(|_| Error::Unavailable)?;
        }
        wonderwilds_content::campaign().map_err(|_| Error::Unavailable)?;
        wonderwilds_content::club().map_err(|_| Error::Unavailable)?;
        wonderwilds_learning::mission::all_skill_projections(
            &wonderwilds_learning::mission::MissionState::default(),
        )
        .map_err(|_| Error::Unavailable)?;
        let content = development_content()?;
        let paired_repository = crate::paired::repository::Repository::new(connection.clone());
        let campaign_repository = crate::campaign::repository::Repository::new(connection.clone());
        let club_repository = crate::club::repository::Repository::new(connection.clone());
        let story_repository: Arc<dyn crate::story::repository::Repository> = match &connection {
            Some(value) => Arc::new(crate::story::repository::PostgresRepository::new(
                value.clone(),
            )),
            None => Arc::new(DisabledStoryRepository),
        };
        let mission_learning_repository: Arc<dyn crate::mission_learning::repository::Repository> =
            match &connection {
                Some(value) => Arc::new(
                    crate::mission_learning::repository::PostgresRepository::new(value.clone()),
                ),
                None => Arc::new(DisabledMissionLearningRepository),
            };
        let auth_store: Arc<dyn crate::identity::workos::AuthStore> = match &connection {
            Some(value) => Arc::new(crate::identity::workos::PostgresAuthStore::new(
                value.clone(),
            )),
            None => Arc::new(crate::identity::workos::DisabledAuthStore),
        };
        let auth_service = crate::identity::workos::AuthService {
            workos: None,
            store: auth_store,
            origin: origin.clone(),
        };
        let (repository, auth, configured): (Arc<dyn Repository>, Arc<dyn Authenticator>, bool) =
            if let Some(connection) = connection {
                crate::db::validate_connection(&connection).map_err(|_| Error::InvalidInput)?;
                (
                    Arc::new(PostgresRepository::new(connection.clone(), content.clone())),
                    Arc::new(DatabaseAuth { connection, origin }),
                    true,
                )
            } else {
                (Arc::new(DisabledRepository), Arc::new(DisabledAuth), false)
            };
        Ok(Self {
            paired_repository,
            campaign_repository,
            club_repository,
            presence: crate::club::presence::PresenceHub::default(),
            auth_service,
            repository,
            auth,
            story_repository,
            mission_learning_repository,
            story_provider: None,
            story_planner: None,
            story_explorer: None,
            content,
            permits: crate::admission::Admission::default(),
            auth_permits: Arc::new(tokio::sync::Semaphore::new(4)),
            guest_signup_limiter: Arc::default(),
            configured,
        })
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let (status, code) = match self {
            Self::InvalidInput => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "UNAUTHENTICATED"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Self::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            Self::RevisionConflict => (StatusCode::CONFLICT, "REVISION_CONFLICT"),
            Self::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
        };
        (status,Json(json!({"schemaVersion":"1.0","code":code,"correlationId":format!("api-{}",NEXT.fetch_add(1,Ordering::Relaxed))}))).into_response()
    }
}
pub fn router(state: AppState) -> Router {
    Router::new()
        .route(
            "/healthz",
            get(|| async { Json(json!({"status":"ok","mode":"authored-development"})) }),
        )
        .route("/readyz", get(ready))
        .route("/api/v1/auth/login", get(crate::identity::workos::login))
        .route(
            "/api/v1/auth/callback",
            get(crate::identity::workos::callback),
        )
        .route(
            "/api/v1/auth/session",
            get(crate::identity::workos::session),
        )
        .route(
            "/api/v1/auth/anonymous",
            post(crate::identity::workos::anonymous),
        )
        .route("/api/v1/auth/logout", post(crate::identity::workos::logout))
        .route(
            "/api/v1/auth/profiles",
            get(crate::identity::workos::list_profiles)
                .post(crate::identity::workos::create_profile),
        )
        .route(
            "/api/v1/auth/profiles/{profile_id}",
            patch(crate::identity::workos::rename_profile),
        )
        .route(
            "/api/v1/household/profiles",
            get(crate::paired::http::profiles),
        )
        .route("/api/v1/paired", get(crate::paired::http::snapshot))
        .route(
            "/api/v1/paired/commands",
            post(crate::paired::http::command),
        )
        .route("/api/v1/club", get(crate::club::http::snapshot))
        .route("/api/v1/club/commands", post(crate::club::http::command))
        .route(
            "/api/v1/club/presence",
            get(crate::club::presence::websocket),
        )
        .route("/api/v1/club/link", get(crate::club::link_cable::snapshot))
        .route(
            "/api/v1/club/link/swap",
            post(crate::club::link_cable::swap),
        )
        .route(
            "/api/v1/club/link/relay",
            post(crate::club::link_cable::relay),
        )
        .route("/api/v1/campaign", get(crate::campaign::http::snapshot))
        .route(
            "/api/v1/campaign/commands",
            post(crate::campaign::http::command),
        )
        .route("/api/v1/story", get(crate::story::http::snapshot))
        .route("/api/v1/story/commands", post(crate::story::http::command))
        .route(
            "/api/v1/mission-learning",
            get(crate::mission_learning::http::snapshot),
        )
        .route(
            "/api/v1/mission-learning/commands",
            post(crate::mission_learning::http::command),
        )
        .route("/api/v1/game", get(snapshot))
        .route("/api/v1/commands", post(command))
        .route("/api/v1/encounters/{id}", get(encounter))
        .route("/api/v1/encounters/{id}/attempts", post(attempt))
        .route("/api/v1/encounters/{id}/hints", post(hint))
        .fallback(|| async { Error::NotFound })
        .layer(DefaultBodyLimit::max(32768))
        .layer(axum::middleware::from_fn_with_state(
            state.permits.clone(),
            crate::admission::limit_clients,
        ))
        .with_state(state)
}
async fn ready(App(state): App<AppState>) -> Result<Json<Value>, Error> {
    if !state.configured {
        return Err(Error::Unavailable);
    }
    let permit = state.permits.acquire().await?;
    tokio::task::spawn_blocking(move||{let _permit=permit;state.repository.readiness()?;state.story_repository.readiness()?;state.campaign_repository.readiness()?;state.paired_repository.readiness()?;state.mission_learning_repository.readiness()?;Ok(Json(json!({"status":"ready","mode":"authored-development","releaseReady":false,"contentReview":"pending"}))) }).await.map_err(|_|Error::Unavailable)?
}
fn now() -> Result<u64, Error> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|n| n.as_secs())
        .map_err(|_| Error::Unavailable)
}
async fn run(
    state: AppState,
    headers: HeaderMap,
    write: bool,
    request: Option<Value>,
    encounter_id: Option<String>,
) -> Result<Json<Value>, Error> {
    state.auth.precheck(&headers, write)?;
    let permit = state.permits.acquire().await?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let timestamp = now()?;
        let identity = state.auth.authenticate(&headers, write, timestamp)?;
        if let Some(request) = request {
            state
                .repository
                .execute(&identity, &request, timestamp)
                .map(Json)
        } else {
            let aggregate = state.repository.read(&identity)?;
            match encounter_id {
                Some(id) => aggregate.public_encounter(&id).map(Json),
                None => aggregate.snapshot(&state.content).map(Json),
            }
        }
    })
    .await
    .map_err(|_| Error::Unavailable)?
}
type Body = Result<Json<Value>, axum::extract::rejection::JsonRejection>;
async fn snapshot(App(state): App<AppState>, headers: HeaderMap) -> Result<Json<Value>, Error> {
    run(state, headers, false, None, None).await
}
async fn encounter(
    App(state): App<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, Error> {
    run(state, headers, false, None, Some(id)).await
}
async fn command(
    App(state): App<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Value>, Error> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    run(state, headers, true, Some(body), None).await
}
async fn route_command(
    state: AppState,
    headers: HeaderMap,
    id: String,
    body: Body,
    kind: &str,
) -> Result<Json<Value>, Error> {
    let Json(body) = body.map_err(|_| Error::InvalidInput)?;
    if body["payload"]["type"] != kind || body["payload"]["encounterId"] != id {
        return Err(Error::InvalidInput);
    }
    run(state, headers, true, Some(body), None).await
}
async fn attempt(
    App(state): App<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Body,
) -> Result<Json<Value>, Error> {
    route_command(state, headers, id, body, "attempt").await
}
async fn hint(
    App(state): App<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Body,
) -> Result<Json<Value>, Error> {
    route_command(state, headers, id, body, "hint").await
}

#[cfg(test)]
mod tests;
