//! Real-time multiplayer presence for the household Meadow over WebSockets.
//!
//! Each household (`parent_id`) shares one Meadow room (`room = "meadow"`) for
//! up to two explorers. Joining notifies existing explorers so they can show a
//! small popup ("Fern has joined the Meadow") and publishes a `meadow.joined`
//! event to Amazon SNS when configured. Unexpected disconnects wait for a short
//! grace period so brief Wi-Fi drops reconnect without another join popup.

use crate::club::sns::{PresenceEventPublisher, PresenceJoinEvent, noop_publisher};
use crate::game::{Error, http::AppState};
use axum::{
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderName, HeaderValue},
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

pub const MEADOW_ROOM: &str = "meadow";
pub const MAX_HOUSEHOLD_EXPLORERS: usize = 2;
pub const MAX_OUTBOUND_QUEUE: usize = 64;
pub const DEFAULT_GRACE_PERIOD: Duration = Duration::from_secs(8);
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
pub const WORLD_WIDTH: f64 = 420.0;
pub const WORLD_HEIGHT: f64 = 240.0;
pub const MEADOW_SPAWN_X: f64 = 61.0;
pub const MEADOW_SPAWN_Y: f64 = 137.0;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerPresence {
    pub profile_id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub facing: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkEmote {
    Wave,
    Cheer,
    WantSwap,
    WantRelay,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenceSwapAction {
    Offer,
    Confirm,
    Cancel,
    Completed,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenceRelayAction {
    Invite,
    Ready,
    StepDone,
    Completed,
    Cancel,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    Move {
        x: f64,
        y: f64,
        #[serde(rename = "targetX")]
        target_x: f64,
        #[serde(rename = "targetY")]
        target_y: f64,
        facing: String,
    },
    LinkWave {
        kind: LinkEmote,
    },
    SwapSignal {
        action: PresenceSwapAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<wonderwilds_domain::club::link_cable::SwapKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    RelaySignal {
        action: PresenceRelayAction,
    },
    Leave,
    Ping,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerMessage {
    Snapshot {
        room: String,
        #[serde(rename = "selfProfileId")]
        self_profile_id: String,
        explorers: Vec<ExplorerPresence>,
    },
    Joined {
        room: String,
        explorer: ExplorerPresence,
    },
    Moved {
        room: String,
        explorer: ExplorerPresence,
    },
    Left {
        room: String,
        #[serde(rename = "profileId")]
        profile_id: String,
        name: String,
    },
    LinkWave {
        room: String,
        #[serde(rename = "profileId")]
        profile_id: String,
        name: String,
        kind: LinkEmote,
    },
    SwapSignal {
        room: String,
        #[serde(rename = "profileId")]
        profile_id: String,
        name: String,
        action: PresenceSwapAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<wonderwilds_domain::club::link_cable::SwapKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    RelaySignal {
        room: String,
        #[serde(rename = "profileId")]
        profile_id: String,
        name: String,
        action: PresenceRelayAction,
    },
    Pong,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PresenceError {
    RoomFull,
}

struct MemberEntry {
    explorer: ExplorerPresence,
    connection_id: u64,
    session_digest: Option<[u8; 32]>,
    sender: Option<mpsc::Sender<ServerMessage>>,
    grace_task: Option<tokio::task::JoinHandle<()>>,
}

fn try_send_or_evict(entry: &mut MemberEntry, message: ServerMessage) {
    if let Some(sender) = &entry.sender
        && sender.try_send(message).is_err()
    {
        entry.sender = None;
    }
}

#[derive(Default)]
struct RoomState {
    members: HashMap<String, MemberEntry>,
}

type RoomKey = (String, String);

struct HubInner {
    rooms: Mutex<HashMap<RoomKey, RoomState>>,
    next_connection_id: AtomicU64,
    publisher: Arc<dyn PresenceEventPublisher>,
    grace_period: Duration,
}

#[derive(Clone)]
pub struct PresenceHub {
    inner: Arc<HubInner>,
}

pub struct JoinHandle {
    pub connection_id: u64,
    pub receiver: mpsc::Receiver<ServerMessage>,
    pub snapshot: Vec<ExplorerPresence>,
    pub fresh_join: bool,
}

impl Default for PresenceHub {
    fn default() -> Self {
        Self::new(noop_publisher(), DEFAULT_GRACE_PERIOD)
    }
}

impl PresenceHub {
    pub fn new(publisher: Arc<dyn PresenceEventPublisher>, grace_period: Duration) -> Self {
        Self {
            inner: Arc::new(HubInner {
                rooms: Mutex::new(HashMap::new()),
                next_connection_id: AtomicU64::new(1),
                publisher,
                grace_period,
            }),
        }
    }

    pub fn with_publisher(publisher: Arc<dyn PresenceEventPublisher>) -> Self {
        Self::new(publisher, DEFAULT_GRACE_PERIOD)
    }

    pub fn can_join(&self, parent_id: &str, room: &str, profile_id: &str) -> bool {
        let rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get(&(parent_id.to_owned(), room.to_owned())) else {
            return true;
        };
        state.members.contains_key(profile_id) || state.members.len() < MAX_HOUSEHOLD_EXPLORERS
    }

    pub fn join(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        name: &str,
        initial_pos: Option<(f64, f64)>,
    ) -> Result<JoinHandle, PresenceError> {
        self.join_with_session(parent_id, room, profile_id, name, initial_pos, None)
    }

    pub fn join_with_session(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        name: &str,
        initial_pos: Option<(f64, f64)>,
        session_digest: Option<[u8; 32]>,
    ) -> Result<JoinHandle, PresenceError> {
        let connection_id = self
            .inner
            .next_connection_id
            .fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(MAX_OUTBOUND_QUEUE);
        let (x, y) = initial_pos
            .map(|(px, py)| clamp_point(px, py))
            .unwrap_or((MEADOW_SPAWN_X, MEADOW_SPAWN_Y));

        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let key = (parent_id.to_owned(), room.to_owned());
        let state = rooms.entry(key).or_default();

        let (fresh_join, broadcast_explorer) =
            if let Some(entry) = state.members.get_mut(profile_id) {
                if let Some(handle) = entry.grace_task.take() {
                    handle.abort();
                }
                entry.connection_id = connection_id;
                entry.session_digest = session_digest;
                entry.sender = Some(tx);
                entry.explorer.name = name.to_owned();
                if initial_pos.is_some() {
                    entry.explorer.x = x;
                    entry.explorer.y = y;
                    entry.explorer.target_x = x;
                    entry.explorer.target_y = y;
                }
                (false, None)
            } else {
                if state.members.len() >= MAX_HOUSEHOLD_EXPLORERS {
                    return Err(PresenceError::RoomFull);
                }
                let explorer = ExplorerPresence {
                    profile_id: profile_id.to_owned(),
                    name: name.to_owned(),
                    x,
                    y,
                    target_x: x,
                    target_y: y,
                    facing: "down".into(),
                };
                state.members.insert(
                    profile_id.to_owned(),
                    MemberEntry {
                        explorer: explorer.clone(),
                        connection_id,
                        session_digest,
                        sender: Some(tx),
                        grace_task: None,
                    },
                );
                (true, Some(explorer))
            };

        let mut snapshot: Vec<ExplorerPresence> = state
            .members
            .iter()
            .filter(|(id, _)| id.as_str() != profile_id)
            .map(|(_, entry)| entry.explorer.clone())
            .collect();
        snapshot.sort_by(|a, b| a.profile_id.cmp(&b.profile_id));

        if let Some(joined_explorer) = broadcast_explorer {
            let message = ServerMessage::Joined {
                room: room.to_owned(),
                explorer: joined_explorer.clone(),
            };
            for (other_id, entry) in &mut state.members {
                if other_id != profile_id {
                    try_send_or_evict(entry, message.clone());
                }
            }
            drop(rooms);

            let publisher = self.inner.publisher.clone();
            let event = PresenceJoinEvent::meadow_joined(
                room,
                parent_id,
                profile_id,
                name,
                unix_now_seconds(),
            );
            tokio::spawn(async move {
                if let Err(error) = publisher.publish_join(event).await {
                    eprintln!("Presence SNS publish failed: {error}");
                }
            });
        }

        Ok(JoinHandle {
            connection_id,
            receiver: rx,
            snapshot,
            fresh_join,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn move_explorer(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
        x: f64,
        y: f64,
        target_x: f64,
        target_y: f64,
        facing: &str,
    ) {
        if ![x, y, target_x, target_y].into_iter().all(f64::is_finite) {
            return;
        }
        let (cx, cy) = clamp_point(x, y);
        let (tx, ty) = clamp_point(target_x, target_y);
        let clean_facing = sanitize_facing(facing);

        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get_mut(&(parent_id.to_owned(), room.to_owned())) else {
            return;
        };
        let Some(entry) = state.members.get_mut(profile_id) else {
            return;
        };
        if entry.connection_id != connection_id {
            return;
        }
        entry.explorer.x = cx;
        entry.explorer.y = cy;
        entry.explorer.target_x = tx;
        entry.explorer.target_y = ty;
        entry.explorer.facing = clean_facing.to_owned();
        let moved_explorer = entry.explorer.clone();

        let message = ServerMessage::Moved {
            room: room.to_owned(),
            explorer: moved_explorer,
        };
        for (other_id, other) in &mut state.members {
            if other_id != profile_id {
                try_send_or_evict(other, message.clone());
            }
        }
    }

    pub fn leave_immediately(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
    ) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let key = (parent_id.to_owned(), room.to_owned());
        let Some(state) = rooms.get_mut(&key) else {
            return;
        };
        let matches_conn = state
            .members
            .get(profile_id)
            .is_some_and(|entry| entry.connection_id == connection_id);
        if !matches_conn {
            return;
        }
        if let Some(mut removed) = state.members.remove(profile_id) {
            if let Some(handle) = removed.grace_task.take() {
                handle.abort();
            }
            let message = ServerMessage::Left {
                room: room.to_owned(),
                profile_id: removed.explorer.profile_id,
                name: removed.explorer.name,
            };
            for entry in state.members.values_mut() {
                try_send_or_evict(entry, message.clone());
            }
        }
        if state.members.is_empty() {
            rooms.remove(&key);
        }
    }

    pub fn broadcast_link_wave(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
        kind: LinkEmote,
    ) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get_mut(&(parent_id.to_owned(), room.to_owned())) else {
            return;
        };
        let Some(name) = state
            .members
            .get(profile_id)
            .filter(|entry| entry.connection_id == connection_id)
            .map(|entry| entry.explorer.name.clone())
        else {
            return;
        };
        let message = ServerMessage::LinkWave {
            room: room.to_owned(),
            profile_id: profile_id.to_owned(),
            name,
            kind,
        };
        for (other_id, entry) in &mut state.members {
            if other_id != profile_id {
                try_send_or_evict(entry, message.clone());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn broadcast_swap_signal(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
        action: PresenceSwapAction,
        kind: Option<wonderwilds_domain::club::link_cable::SwapKind>,
        id: Option<String>,
    ) {
        // Completion announcements are server-authoritative only (broadcast via notify_room on DB commit).
        if action == PresenceSwapAction::Completed {
            return;
        }
        if let Some(ref value) = id
            && (!valid_structured_id(value) || !is_catalog_swap_id(kind, value))
        {
            return;
        }
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get_mut(&(parent_id.to_owned(), room.to_owned())) else {
            return;
        };
        let Some(name) = state
            .members
            .get(profile_id)
            .filter(|entry| entry.connection_id == connection_id)
            .map(|entry| entry.explorer.name.clone())
        else {
            return;
        };
        let message = ServerMessage::SwapSignal {
            room: room.to_owned(),
            profile_id: profile_id.to_owned(),
            name,
            action,
            kind,
            id,
        };
        for (other_id, entry) in &mut state.members {
            if other_id != profile_id {
                try_send_or_evict(entry, message.clone());
            }
        }
    }

    pub fn broadcast_relay_signal(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
        action: PresenceRelayAction,
    ) {
        // Completion announcements are server-authoritative only (broadcast via notify_room on DB commit).
        if action == PresenceRelayAction::Completed {
            return;
        }
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get_mut(&(parent_id.to_owned(), room.to_owned())) else {
            return;
        };
        let Some(name) = state
            .members
            .get(profile_id)
            .filter(|entry| entry.connection_id == connection_id)
            .map(|entry| entry.explorer.name.clone())
        else {
            return;
        };
        let message = ServerMessage::RelaySignal {
            room: room.to_owned(),
            profile_id: profile_id.to_owned(),
            name,
            action,
        };
        for (other_id, entry) in &mut state.members {
            if other_id != profile_id {
                try_send_or_evict(entry, message.clone());
            }
        }
    }

    /// Broadcasts an authoritative server-originated Link Cable notification to every
    /// explorer currently connected to the household's room.
    pub fn notify_room(&self, parent_id: &str, room: &str, message: ServerMessage) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = rooms.get_mut(&(parent_id.to_owned(), room.to_owned())) else {
            return;
        };
        for entry in state.members.values_mut() {
            try_send_or_evict(entry, message.clone());
        }
    }

    pub fn disconnect_with_grace(
        &self,
        parent_id: &str,
        room: &str,
        profile_id: &str,
        connection_id: u64,
    ) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let key = (parent_id.to_owned(), room.to_owned());
        let Some(state) = rooms.get_mut(&key) else {
            return;
        };
        let Some(entry) = state.members.get_mut(profile_id) else {
            return;
        };
        if entry.connection_id != connection_id {
            return;
        }
        entry.sender = None;
        if let Some(previous) = entry.grace_task.take() {
            previous.abort();
        }
        let hub = self.clone();
        let parent_owned = parent_id.to_owned();
        let room_owned = room.to_owned();
        let profile_owned = profile_id.to_owned();
        let grace = self.inner.grace_period;
        entry.grace_task = Some(tokio::spawn(async move {
            tokio::time::sleep(grace).await;
            hub.expire_grace(&parent_owned, &room_owned, &profile_owned, connection_id);
        }));
    }

    pub fn revoke_session(&self, session_digest: &[u8; 32]) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let mut empty_keys = Vec::new();
        for (key, state) in rooms.iter_mut() {
            let room_name = key.1.clone();
            let matching_ids: Vec<String> = state
                .members
                .iter()
                .filter(|(_, entry)| entry.session_digest.as_ref() == Some(session_digest))
                .map(|(id, _)| id.clone())
                .collect();
            for profile_id in matching_ids {
                if let Some(mut removed) = state.members.remove(&profile_id) {
                    if let Some(handle) = removed.grace_task.take() {
                        handle.abort();
                    }
                    let message = ServerMessage::Left {
                        room: room_name.clone(),
                        profile_id: removed.explorer.profile_id,
                        name: removed.explorer.name,
                    };
                    for entry in state.members.values_mut() {
                        try_send_or_evict(entry, message.clone());
                    }
                }
            }
            if state.members.is_empty() {
                empty_keys.push(key.clone());
            }
        }
        for key in empty_keys {
            rooms.remove(&key);
        }
    }

    fn expire_grace(&self, parent_id: &str, room: &str, profile_id: &str, connection_id: u64) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let key = (parent_id.to_owned(), room.to_owned());
        let Some(state) = rooms.get_mut(&key) else {
            return;
        };
        let still_disconnected = state
            .members
            .get(profile_id)
            .is_some_and(|entry| entry.connection_id == connection_id && entry.sender.is_none());
        if !still_disconnected {
            return;
        }
        if let Some(removed) = state.members.remove(profile_id) {
            let message = ServerMessage::Left {
                room: room.to_owned(),
                profile_id: removed.explorer.profile_id,
                name: removed.explorer.name,
            };
            for entry in state.members.values_mut() {
                try_send_or_evict(entry, message.clone());
            }
        }
        if state.members.is_empty() {
            rooms.remove(&key);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceQuery {
    pub profile_id: String,
    pub room: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

pub(crate) async fn websocket(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PresenceQuery>,
    ws: WebSocketUpgrade,
) -> Result<Response, Error> {
    let room = query.room.unwrap_or_else(|| MEADOW_ROOM.to_owned());
    if room != MEADOW_ROOM {
        return Err(Error::InvalidInput);
    }
    if query.profile_id.len() != 36 {
        return Err(Error::Forbidden);
    }
    // Fail closed on missing or cross-origin WebSocket upgrades (CSWSH protection).
    let origin = headers
        .get("origin")
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::Forbidden)?;
    if origin != state.auth_service.origin {
        return Err(Error::Forbidden);
    }

    let initial_pos = match (query.x, query.y) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Some((x, y)),
        _ => None,
    };

    let session_digest = crate::identity::workos::session_token_digest(&headers);
    let mut auth_headers = headers.clone();
    let profile_header = HeaderValue::from_str(&query.profile_id).map_err(|_| Error::Forbidden)?;
    auth_headers.insert(
        HeaderName::from_static("x-wonderwilds-profile"),
        profile_header,
    );

    state.auth.precheck(&auth_headers, false)?;
    let permit = state.permits.acquire().await?;
    let auth_state = state.clone();
    let check_headers = auth_headers.clone();
    let (identity, explorer_name) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = unix_now_seconds();
        let identity = auth_state.auth.authenticate(&check_headers, false, now)?;
        let explorer_name =
            resolve_explorer_name(&auth_state, &identity.parent_id, &identity.profile_id);
        Ok::<_, Error>((identity, explorer_name))
    })
    .await
    .map_err(|_| Error::Unavailable)??;

    if !state
        .presence
        .can_join(&identity.parent_id, &room, &identity.profile_id)
    {
        return Err(Error::RevisionConflict);
    }

    Ok(ws.max_message_size(4096).on_upgrade(move |socket| {
        handle_socket(
            socket,
            state,
            auth_headers,
            session_digest,
            identity.parent_id,
            room,
            identity.profile_id,
            explorer_name,
            initial_pos,
        )
    }))
}

fn resolve_explorer_name(state: &AppState, parent_id: &str, profile_id: &str) -> String {
    match state.auth_service.store.list_profiles(parent_id) {
        Ok(profiles) => {
            for (index, profile) in profiles.iter().enumerate() {
                if profile.id == profile_id {
                    if let Some(name) = profile
                        .display_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        return name.to_owned();
                    }
                    return format!("Player {}", index + 1);
                }
            }
            "Explorer".into()
        }
        Err(_) => "Explorer".into(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_socket(
    socket: WebSocket,
    state: AppState,
    auth_headers: HeaderMap,
    session_digest: Option<[u8; 32]>,
    parent_id: String,
    room: String,
    profile_id: String,
    explorer_name: String,
    initial_pos: Option<(f64, f64)>,
) {
    let hub = state.presence.clone();
    let Ok(join) = hub.join_with_session(
        &parent_id,
        &room,
        &profile_id,
        &explorer_name,
        initial_pos,
        session_digest,
    ) else {
        return;
    };

    let (mut ws_tx, mut ws_rx) = socket.split();
    let initial_snapshot = ServerMessage::Snapshot {
        room: room.clone(),
        self_profile_id: profile_id.clone(),
        explorers: join.snapshot,
    };
    if let Ok(text) = serde_json::to_string(&initial_snapshot)
        && ws_tx.send(Message::Text(text.into())).await.is_err()
    {
        hub.disconnect_with_grace(&parent_id, &room, &profile_id, join.connection_id);
        return;
    }

    let mut rx = join.receiver;
    let mut send_task = tokio::spawn(async move {
        let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        heartbeat.tick().await;
        loop {
            tokio::select! {
                maybe_msg = rx.recv() => {
                    let Some(message) = maybe_msg else {
                        let _ = ws_tx.send(Message::Close(None)).await;
                        break;
                    };
                    let Ok(text) = serde_json::to_string(&message) else { continue };
                    if ws_tx.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                _ = heartbeat.tick() => {
                    if ws_tx.send(Message::Ping(Vec::new().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut explicit_leave = false;
    let mut auth_recheck = tokio::time::interval(HEARTBEAT_INTERVAL);
    auth_recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    auth_recheck.tick().await;
    loop {
        let frame = tokio::select! {
            _ = &mut send_task => break,
            _ = auth_recheck.tick() => {
                if !recheck_session(&state, &auth_headers).await {
                    explicit_leave = true;
                    hub.leave_immediately(&parent_id, &room, &profile_id, join.connection_id);
                    break;
                }
                continue;
            }
            maybe_frame = ws_rx.next() => {
                let Some(frame) = maybe_frame else { break };
                frame
            }
        };
        match frame {
            Ok(Message::Text(text)) => {
                if let Ok(message) = serde_json::from_str::<ClientMessage>(&text) {
                    match message {
                        ClientMessage::Move {
                            x,
                            y,
                            target_x,
                            target_y,
                            facing,
                        } => {
                            hub.move_explorer(
                                &parent_id,
                                &room,
                                &profile_id,
                                join.connection_id,
                                x,
                                y,
                                target_x,
                                target_y,
                                &facing,
                            );
                        }
                        ClientMessage::LinkWave { kind } => {
                            hub.broadcast_link_wave(
                                &parent_id,
                                &room,
                                &profile_id,
                                join.connection_id,
                                kind,
                            );
                        }
                        ClientMessage::SwapSignal { action, kind, id } => {
                            hub.broadcast_swap_signal(
                                &parent_id,
                                &room,
                                &profile_id,
                                join.connection_id,
                                action,
                                kind,
                                id,
                            );
                        }
                        ClientMessage::RelaySignal { action } => {
                            hub.broadcast_relay_signal(
                                &parent_id,
                                &room,
                                &profile_id,
                                join.connection_id,
                                action,
                            );
                        }
                        ClientMessage::Leave => {
                            explicit_leave = true;
                            hub.leave_immediately(
                                &parent_id,
                                &room,
                                &profile_id,
                                join.connection_id,
                            );
                            break;
                        }
                        ClientMessage::Ping => {
                            // Keepalive ping from client; reply with Pong via room channel.
                            let mut rooms =
                                hub.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(state) = rooms.get_mut(&(parent_id.clone(), room.clone()))
                                && let Some(entry) = state.members.get_mut(&profile_id)
                                && entry.connection_id == join.connection_id
                            {
                                try_send_or_evict(entry, ServerMessage::Pong);
                            }
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_)) => {}
            Err(_) => break,
        }
    }

    send_task.abort();
    if !explicit_leave {
        hub.disconnect_with_grace(&parent_id, &room, &profile_id, join.connection_id);
    }
}

/// Fails closed: a recheck that cannot get a reserved permit in time, or that
/// does not finish before the next recheck is due, counts as a failed recheck
/// and the socket is closed.
async fn recheck_session(state: &AppState, auth_headers: &HeaderMap) -> bool {
    let Some(permit) = state.permits.acquire_presence_recheck().await else {
        return false;
    };
    let auth_state = state.clone();
    let headers = auth_headers.clone();
    let check = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = unix_now_seconds();
        auth_state.auth.authenticate(&headers, false, now).is_ok()
    });
    matches!(
        tokio::time::timeout(HEARTBEAT_INTERVAL, check).await,
        Ok(Ok(true))
    )
}

fn clamp_point(x: f64, y: f64) -> (f64, f64) {
    (x.clamp(0.0, WORLD_WIDTH), y.clamp(0.0, WORLD_HEIGHT))
}

fn sanitize_facing(facing: &str) -> &'static str {
    match facing {
        "up" => "up",
        "left" => "left",
        "right" => "right",
        _ => "down",
    }
}

fn unix_now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn valid_structured_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn is_catalog_swap_id(
    kind: Option<wonderwilds_domain::club::link_cable::SwapKind>,
    value: &str,
) -> bool {
    static CATALOG: std::sync::OnceLock<Option<wonderwilds_domain::club::ClubDefinition>> =
        std::sync::OnceLock::new();
    let Some(def) = CATALOG
        .get_or_init(|| super::repository::definition().ok())
        .as_ref()
    else {
        return false;
    };
    match kind {
        Some(wonderwilds_domain::club::link_cable::SwapKind::Treat) => {
            def.items.contains_key(value)
        }
        Some(wonderwilds_domain::club::link_cable::SwapKind::Postcard) => {
            def.scenes.contains_key(value)
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::sns::PublishFuture;
    use tokio::sync::Notify;

    struct SpyPublisher {
        events: Mutex<Vec<PresenceJoinEvent>>,
        notify: Notify,
    }

    impl SpyPublisher {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                events: Mutex::new(Vec::new()),
                notify: Notify::new(),
            })
        }

        fn snapshot(&self) -> Vec<PresenceJoinEvent> {
            self.events.lock().unwrap().clone()
        }
    }

    impl PresenceEventPublisher for SpyPublisher {
        fn publish_join(&self, event: PresenceJoinEvent) -> PublishFuture<'_> {
            Box::pin(async move {
                self.events.lock().unwrap().push(event);
                self.notify.notify_waiters();
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn two_household_explorers_join_move_and_publish_sns_events() {
        let spy = SpyPublisher::new();
        let hub = PresenceHub::new(spy.clone(), Duration::from_millis(80));

        let mut alice = hub
            .join(
                "household-1",
                MEADOW_ROOM,
                "profile-a",
                "Rowan",
                Some((60.0, 130.0)),
            )
            .unwrap();
        assert!(alice.fresh_join);
        assert!(alice.snapshot.is_empty());

        let mut fern = hub
            .join(
                "household-1",
                MEADOW_ROOM,
                "profile-b",
                "Fern",
                Some((120.0, 140.0)),
            )
            .unwrap();
        assert!(fern.fresh_join);
        assert_eq!(fern.snapshot.len(), 1);
        assert_eq!(fern.snapshot[0].name, "Rowan");

        // Rowan receives the join notification for Fern.
        let joined = alice.receiver.recv().await.unwrap();
        assert_eq!(
            joined,
            ServerMessage::Joined {
                room: MEADOW_ROOM.into(),
                explorer: ExplorerPresence {
                    profile_id: "profile-b".into(),
                    name: "Fern".into(),
                    x: 120.0,
                    y: 140.0,
                    target_x: 120.0,
                    target_y: 140.0,
                    facing: "down".into(),
                }
            }
        );

        // Fern clicks a spot and Rowan receives the movement target.
        hub.move_explorer(
            "household-1",
            MEADOW_ROOM,
            "profile-b",
            fern.connection_id,
            120.0,
            140.0,
            210.0,
            115.0,
            "right",
        );
        let moved = alice.receiver.recv().await.unwrap();
        assert_eq!(
            moved,
            ServerMessage::Moved {
                room: MEADOW_ROOM.into(),
                explorer: ExplorerPresence {
                    profile_id: "profile-b".into(),
                    name: "Fern".into(),
                    x: 120.0,
                    y: 140.0,
                    target_x: 210.0,
                    target_y: 115.0,
                    facing: "right".into(),
                }
            }
        );
        // Fern does not receive their own movement echo.
        assert!(fern.receiver.try_recv().is_err());

        // Wait briefly for the spawned SNS tasks to complete.
        tokio::time::sleep(Duration::from_millis(20)).await;
        let published = spy.snapshot();
        assert_eq!(published.len(), 2);
        assert_eq!(published[0].explorer_name, "Rowan");
        assert_eq!(published[1].explorer_name, "Fern");
        assert_eq!(published[1].event_type, "meadow.joined");
        assert_eq!(published[1].household_id, "household-1");
    }

    #[tokio::test]
    async fn disconnect_grace_period_avoids_duplicate_join_popup_on_quick_reconnect() {
        let spy = SpyPublisher::new();
        let hub = PresenceHub::new(spy.clone(), Duration::from_millis(120));

        let mut rowan = hub
            .join("household-1", MEADOW_ROOM, "profile-a", "Rowan", None)
            .unwrap();
        let fern = hub
            .join("household-1", MEADOW_ROOM, "profile-b", "Fern", None)
            .unwrap();
        let _ = rowan.receiver.recv().await.unwrap();

        // Simulate a brief Wi-Fi drop for Fern.
        hub.disconnect_with_grace("household-1", MEADOW_ROOM, "profile-b", fern.connection_id);
        tokio::time::sleep(Duration::from_millis(30)).await;

        // Fern reconnects before the 120ms grace period expires.
        let fern_reconnected = hub
            .join("household-1", MEADOW_ROOM, "profile-b", "Fern", None)
            .unwrap();
        assert!(!fern_reconnected.fresh_join);
        assert_eq!(fern_reconnected.snapshot.len(), 1);
        assert_eq!(fern_reconnected.snapshot[0].name, "Rowan");

        // Wait past the original grace period; Rowan should see neither Left nor another Joined.
        tokio::time::sleep(Duration::from_millis(140)).await;
        assert!(rowan.receiver.try_recv().is_err());

        // SNS should only have the 2 initial joins (no duplicate join for reconnect).
        assert_eq!(spy.snapshot().len(), 2);

        // Now Fern actually closes the tab and does not reconnect.
        hub.disconnect_with_grace(
            "household-1",
            MEADOW_ROOM,
            "profile-b",
            fern_reconnected.connection_id,
        );
        let left = tokio::time::timeout(Duration::from_millis(300), rowan.receiver.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            left,
            ServerMessage::Left {
                room: MEADOW_ROOM.into(),
                profile_id: "profile-b".into(),
                name: "Fern".into(),
            }
        );
    }

    #[tokio::test]
    async fn explicit_leave_removes_immediately_and_enforces_household_isolation_and_capacity() {
        let hub = PresenceHub::new(noop_publisher(), Duration::from_secs(10));

        let mut p1 = hub
            .join("household-a", MEADOW_ROOM, "profile-1", "Rowan", None)
            .unwrap();
        let p2 = hub
            .join("household-a", MEADOW_ROOM, "profile-2", "Fern", None)
            .unwrap();
        let _ = p1.receiver.recv().await.unwrap();

        // Third distinct explorer in the same household is rejected while 2 are present.
        assert!(!hub.can_join("household-a", MEADOW_ROOM, "profile-3"));
        assert_eq!(
            hub.join("household-a", MEADOW_ROOM, "profile-3", "Moss", None)
                .err(),
            Some(PresenceError::RoomFull)
        );

        // Another household has its own isolated Meadow.
        let other = hub
            .join("household-b", MEADOW_ROOM, "profile-9", "Clover", None)
            .unwrap();
        assert!(other.snapshot.is_empty());
        assert!(p1.receiver.try_recv().is_err());

        // Explicit leave frees the slot immediately without waiting for grace period.
        hub.leave_immediately("household-a", MEADOW_ROOM, "profile-2", p2.connection_id);
        let left = p1.receiver.recv().await.unwrap();
        assert_eq!(
            left,
            ServerMessage::Left {
                room: MEADOW_ROOM.into(),
                profile_id: "profile-2".into(),
                name: "Fern".into(),
            }
        );
        assert!(hub.can_join("household-a", MEADOW_ROOM, "profile-3"));
    }

    #[tokio::test]
    async fn websocket_endpoint_enforces_origin_and_streams_presence_events() {
        use crate::game::{
            Identity,
            http::{Authenticator, router},
        };
        use crate::identity::postgres::ChildProfile;
        use crate::identity::workos::AuthStore;
        use tokio_tungstenite::tungstenite::{
            Message as WsMessage, client::IntoClientRequest, http::HeaderValue as WsHeaderValue,
        };

        const PROFILE_ROWAN: &str = "11111111-1111-4111-8111-111111111111";
        const PROFILE_FERN: &str = "22222222-2222-4222-8222-222222222222";
        const ORIGIN: &str = "http://127.0.0.1:5173";

        struct TestAuth;
        impl Authenticator for TestAuth {
            fn authenticate(
                &self,
                headers: &HeaderMap,
                _write: bool,
                _now: u64,
            ) -> Result<Identity, Error> {
                let profile = headers
                    .get("x-wonderwilds-profile")
                    .and_then(|v| v.to_str().ok())
                    .ok_or(Error::Forbidden)?;
                if profile == PROFILE_ROWAN || profile == PROFILE_FERN {
                    Ok(Identity {
                        parent_id: "household-ws".into(),
                        profile_id: profile.into(),
                        session_id: "session-ws".into(),
                    })
                } else {
                    Err(Error::Forbidden)
                }
            }
        }

        struct TestProfiles;
        impl AuthStore for TestProfiles {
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
            ) -> Result<Option<crate::identity::postgres::SessionSummary>, Error> {
                Err(Error::Unavailable)
            }
            fn revoke_session(&self, _: &[u8; 32]) -> Result<(), Error> {
                Err(Error::Unavailable)
            }
            fn list_profiles(&self, parent_id: &str) -> Result<Vec<ChildProfile>, Error> {
                if parent_id != "household-ws" {
                    return Ok(Vec::new());
                }
                Ok(vec![
                    ChildProfile {
                        id: PROFILE_ROWAN.into(),
                        display_name: Some("Rowan".into()),
                        learner_age: Some(7),
                        adopted: true,
                    },
                    ChildProfile {
                        id: PROFILE_FERN.into(),
                        display_name: Some("Fern".into()),
                        learner_age: Some(9),
                        adopted: true,
                    },
                ])
            }
        }

        let spy = SpyPublisher::new();
        let mut state = AppState::development(None, ORIGIN.into()).unwrap();
        state.auth = Arc::new(TestAuth);
        state.auth_service.store = Arc::new(TestProfiles);
        state.presence = PresenceHub::new(spy.clone(), Duration::from_millis(80));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router(state)).await;
        });

        // Cross-origin upgrade must fail closed.
        let mut bad_req =
            format!("ws://{addr}/api/v1/club/presence?profileId={PROFILE_ROWAN}&room=meadow")
                .into_client_request()
                .unwrap();
        bad_req
            .headers_mut()
            .insert("origin", WsHeaderValue::from_static("https://evil.example"));
        assert!(tokio_tungstenite::connect_async(bad_req).await.is_err());

        // Rowan connects with valid Origin.
        let mut rowan_req = format!(
            "ws://{addr}/api/v1/club/presence?profileId={PROFILE_ROWAN}&room=meadow&x=61&y=137"
        )
        .into_client_request()
        .unwrap();
        rowan_req
            .headers_mut()
            .insert("origin", WsHeaderValue::from_static(ORIGIN));
        let (mut rowan_ws, _) = tokio_tungstenite::connect_async(rowan_req).await.unwrap();
        let first_frame = rowan_ws.next().await.unwrap().unwrap();
        let first_msg: ServerMessage =
            serde_json::from_str(first_frame.to_text().unwrap()).unwrap();
        assert_eq!(
            first_msg,
            ServerMessage::Snapshot {
                room: MEADOW_ROOM.into(),
                self_profile_id: PROFILE_ROWAN.into(),
                explorers: vec![],
            }
        );

        // Fern connects to the same household Meadow.
        let mut fern_req = format!(
            "ws://{addr}/api/v1/club/presence?profileId={PROFILE_FERN}&room=meadow&x=80&y=140"
        )
        .into_client_request()
        .unwrap();
        fern_req
            .headers_mut()
            .insert("origin", WsHeaderValue::from_static(ORIGIN));
        let (mut fern_ws, _) = tokio_tungstenite::connect_async(fern_req).await.unwrap();

        let fern_snap: ServerMessage =
            serde_json::from_str(fern_ws.next().await.unwrap().unwrap().to_text().unwrap())
                .unwrap();
        assert!(
            matches!(fern_snap, ServerMessage::Snapshot { explorers, .. } if explorers.len() == 1 && explorers[0].name == "Rowan")
        );

        let rowan_join: ServerMessage =
            serde_json::from_str(rowan_ws.next().await.unwrap().unwrap().to_text().unwrap())
                .unwrap();
        assert!(
            matches!(rowan_join, ServerMessage::Joined { explorer, .. } if explorer.name == "Fern")
        );

        // Fern clicks a destination; Rowan receives the movement target.
        let move_msg = serde_json::to_string(&ClientMessage::Move {
            x: 80.0,
            y: 140.0,
            target_x: 200.0,
            target_y: 120.0,
            facing: "right".into(),
        })
        .unwrap();
        fern_ws
            .send(WsMessage::Text(move_msg.into()))
            .await
            .unwrap();
        let rowan_move: ServerMessage =
            serde_json::from_str(rowan_ws.next().await.unwrap().unwrap().to_text().unwrap())
                .unwrap();
        assert!(matches!(
            rowan_move,
            ServerMessage::Moved { explorer, .. }
            if explorer.name == "Fern" && (explorer.target_x - 200.0).abs() < 0.01
        ));

        // Fern explicitly leaves; Rowan receives Left immediately.
        let leave_msg = serde_json::to_string(&ClientMessage::Leave).unwrap();
        fern_ws
            .send(WsMessage::Text(leave_msg.into()))
            .await
            .unwrap();
        let rowan_left: ServerMessage =
            serde_json::from_str(rowan_ws.next().await.unwrap().unwrap().to_text().unwrap())
                .unwrap();
        assert_eq!(
            rowan_left,
            ServerMessage::Left {
                room: MEADOW_ROOM.into(),
                profile_id: PROFILE_FERN.into(),
                name: "Fern".into(),
            }
        );

        // Opening a second tab for Rowan closes the superseded first tab's socket cleanly.
        let mut rowan_tab2_req =
            format!("ws://{addr}/api/v1/club/presence?profileId={PROFILE_ROWAN}&room=meadow")
                .into_client_request()
                .unwrap();
        rowan_tab2_req
            .headers_mut()
            .insert("origin", WsHeaderValue::from_static(ORIGIN));
        let (mut rowan_tab2_ws, _) = tokio_tungstenite::connect_async(rowan_tab2_req)
            .await
            .unwrap();
        let _tab2_snap = rowan_tab2_ws.next().await.unwrap().unwrap();
        let tab1_next = tokio::time::timeout(Duration::from_secs(2), rowan_ws.next())
            .await
            .expect("superseded tab should close promptly");
        assert!(matches!(tab1_next, None | Some(Ok(WsMessage::Close(_)))));

        tokio::time::sleep(Duration::from_millis(20)).await;
        let events = spy.snapshot();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].explorer_name, "Fern");

        server.abort();
    }

    #[tokio::test]
    async fn slow_socket_is_evicted_once_outbound_queue_is_full() {
        let hub = PresenceHub::new(noop_publisher(), Duration::from_secs(5));
        let mut slow = hub
            .join("household-slow", MEADOW_ROOM, "profile-a", "Rowan", None)
            .unwrap();
        let fast = hub
            .join("household-slow", MEADOW_ROOM, "profile-b", "Fern", None)
            .unwrap();

        // Drain initial Joined notification so the bounded queue starts empty.
        assert!(matches!(
            slow.receiver.recv().await,
            Some(ServerMessage::Joined { .. })
        ));

        for i in 0..=MAX_OUTBOUND_QUEUE {
            hub.move_explorer(
                "household-slow",
                MEADOW_ROOM,
                "profile-b",
                fast.connection_id,
                10.0 + i as f64,
                20.0,
                30.0,
                40.0,
                "right",
            );
        }

        // Exactly MAX_OUTBOUND_QUEUE messages were queued, then the sender was dropped (channel closed).
        let mut received = 0;
        while slow.receiver.recv().await.is_some() {
            received += 1;
        }
        assert_eq!(received, MAX_OUTBOUND_QUEUE);
    }

    #[tokio::test]
    async fn session_recheck_fails_closed_when_reserved_permits_are_busy() {
        use crate::admission::{Admission, Limits};
        use crate::game::{Identity, http::Authenticator};

        struct AllowAll;
        impl Authenticator for AllowAll {
            fn authenticate(&self, _: &HeaderMap, _: bool, _: u64) -> Result<Identity, Error> {
                Ok(Identity {
                    parent_id: "household-recheck".into(),
                    profile_id: "profile-a".into(),
                    session_id: "session-recheck".into(),
                })
            }
        }

        let mut state = AppState::development(None, "http://127.0.0.1:5173".into()).unwrap();
        state.auth = Arc::new(AllowAll);
        state.permits = Admission::new(
            Limits {
                general: 1,
                presence_recheck: 1,
                permit_wait: Duration::from_millis(20),
                recheck_wait: Duration::from_millis(20),
                ..Limits::default()
            },
            false,
        );
        let headers = HeaderMap::new();

        // A flood of ordinary requests cannot starve the reserved recheck pool.
        let _flood = state.permits.acquire().await.unwrap();
        assert!(recheck_session(&state, &headers).await);

        // When no recheck permit frees up in time, the recheck fails closed.
        let _busy = state.permits.acquire_presence_recheck().await.unwrap();
        assert!(!recheck_session(&state, &headers).await);
    }

    #[tokio::test]
    async fn revoking_session_immediately_removes_only_matching_connections() {
        let hub = PresenceHub::new(noop_publisher(), Duration::from_secs(8));
        let session_a = [1u8; 32];
        let session_b = [2u8; 32];
        let mut rowan = hub
            .join_with_session(
                "household-auth",
                MEADOW_ROOM,
                "profile-a",
                "Rowan",
                None,
                Some(session_a),
            )
            .unwrap();
        let mut fern = hub
            .join_with_session(
                "household-auth",
                MEADOW_ROOM,
                "profile-b",
                "Fern",
                None,
                Some(session_b),
            )
            .unwrap();
        assert!(matches!(
            rowan.receiver.recv().await,
            Some(ServerMessage::Joined { .. })
        ));

        hub.revoke_session(&session_a);

        // Rowan's channel is closed immediately; Fern receives Left and stays connected.
        assert!(rowan.receiver.recv().await.is_none());
        assert_eq!(
            fern.receiver.recv().await,
            Some(ServerMessage::Left {
                room: MEADOW_ROOM.into(),
                profile_id: "profile-a".into(),
                name: "Rowan".into(),
            })
        );
    }

    #[tokio::test]
    async fn link_cable_structured_signals_stay_in_household_and_reject_free_text() {
        let hub = PresenceHub::default();
        let mut rowan = hub
            .join("house-link", MEADOW_ROOM, "p-rowan", "Rowan", None)
            .unwrap();
        let mut fern = hub
            .join("house-link", MEADOW_ROOM, "p-fern", "Fern", None)
            .unwrap();
        let mut outsider = hub
            .join("house-other", MEADOW_ROOM, "p-out", "Pip", None)
            .unwrap();
        let _ = rowan.receiver.recv().await; // Fern joined

        hub.broadcast_link_wave(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            LinkEmote::WantSwap,
        );
        assert_eq!(
            fern.receiver.recv().await,
            Some(ServerMessage::LinkWave {
                room: MEADOW_ROOM.into(),
                profile_id: "p-rowan".into(),
                name: "Rowan".into(),
                kind: LinkEmote::WantSwap,
            })
        );

        // Free-text payload, unknown catalog IDs, and forged client completions are dropped silently.
        hub.broadcast_swap_signal(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            PresenceSwapAction::Offer,
            Some(wonderwilds_domain::club::link_cable::SwapKind::Treat),
            Some("hello free text!".into()),
        );
        hub.broadcast_swap_signal(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            PresenceSwapAction::Offer,
            Some(wonderwilds_domain::club::link_cable::SwapKind::Treat),
            Some("meet_me_outside_custom_text".into()),
        );
        hub.broadcast_swap_signal(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            PresenceSwapAction::Completed,
            None,
            None,
        );
        hub.broadcast_relay_signal(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            PresenceRelayAction::Completed,
        );
        assert!(fern.receiver.try_recv().is_err());
        // Valid structured item identifier is delivered.
        hub.broadcast_swap_signal(
            "house-link",
            MEADOW_ROOM,
            "p-rowan",
            rowan.connection_id,
            PresenceSwapAction::Offer,
            Some(wonderwilds_domain::club::link_cable::SwapKind::Treat),
            Some("sunberry".into()),
        );
        assert_eq!(
            fern.receiver.recv().await,
            Some(ServerMessage::SwapSignal {
                room: MEADOW_ROOM.into(),
                profile_id: "p-rowan".into(),
                name: "Rowan".into(),
                action: PresenceSwapAction::Offer,
                kind: Some(wonderwilds_domain::club::link_cable::SwapKind::Treat),
                id: Some("sunberry".into()),
            })
        );

        hub.broadcast_relay_signal(
            "house-link",
            MEADOW_ROOM,
            "p-fern",
            fern.connection_id,
            PresenceRelayAction::Invite,
        );
        assert_eq!(
            rowan.receiver.recv().await,
            Some(ServerMessage::RelaySignal {
                room: MEADOW_ROOM.into(),
                profile_id: "p-fern".into(),
                name: "Fern".into(),
                action: PresenceRelayAction::Invite,
            })
        );

        // Outsider household never receives any signal.
        assert!(outsider.receiver.try_recv().is_err());
    }
}
