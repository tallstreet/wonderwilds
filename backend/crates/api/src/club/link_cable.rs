//! Safe Link Cable HTTP handlers and PostgreSQL repository:
//! - Structured no-free-text treat & postcard swaps across household profiles
//! - 2-player age-adapted Rescue Relay (with solo fallback) using authoritative
//!   Rust curriculum selection and answer assessment
//! - Meadow presence notifications when swaps or relays update/complete
use crate::club::presence::{
    MEADOW_ROOM, PresenceHub, PresenceRelayAction, PresenceSwapAction, ServerMessage,
};
use crate::club::repository::{definition, load_profile_state, save_profile_state_with_receipt};
use crate::game::{Error, Identity, http::AppState};
use axum::{Json, extract::State, http::HeaderMap};
use postgres::Transaction;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use wonderwilds_domain::club::{
    ClubEffect,
    link_cable::{
        self, LinkCableError, RelayCommand, RelayMode, RelayState, SwapCommand, SwapOffer,
        SwapState,
    },
};
use wonderwilds_learning::mission::{self, MissionAnswer, MissionState, Support, SupportKind};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PendingRelayActivity {
    id: String,
    skill_id: String,
    seed: u64,
    hint_count: u8,
    worked_example: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revealed_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_feedback: Option<Value>,
}

type RelayActivityMap = BTreeMap<String, PendingRelayActivity>;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RelayRequest {
    StartCoop {
        #[serde(rename = "partnerProfileId")]
        partner_profile_id: String,
    },
    StartSolo,
    Cancel,
    BeginQuestion,
    RequestHint,
    SubmitAnswer {
        answer: MissionAnswer,
    },
    ContinueSupported,
}

fn map_link_error(err: LinkCableError) -> Error {
    match err {
        LinkCableError::Invalid => Error::InvalidInput,
        LinkCableError::Forbidden => Error::Forbidden,
        LinkCableError::Conflict => Error::RevisionConflict,
    }
}

fn is_valid_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

fn validate_command_envelope(request: &Value) -> Result<(&str, Value), Error> {
    let map = request.as_object().ok_or(Error::InvalidInput)?;
    if map.len() != 2 || !map.contains_key("commandId") || !map.contains_key("payload") {
        return Err(Error::InvalidInput);
    }
    let command_id = map
        .get("commandId")
        .and_then(|v| v.as_str())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 120
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
        })
        .ok_or(Error::InvalidInput)?;
    let payload = map.get("payload").cloned().ok_or(Error::InvalidInput)?;
    if serde_json::to_vec(&payload).is_ok_and(|b| b.len() > 4096) {
        return Err(Error::InvalidInput);
    }
    Ok((command_id, payload))
}

fn setup_household_tx(tx: &mut Transaction<'_>, identity: &Identity) -> Result<(), Error> {
    tx.batch_execute("SET LOCAL statement_timeout='2000ms';SET LOCAL lock_timeout='1000ms';")
        .map_err(|_| Error::Unavailable)?;
    tx.query_one(
        "SELECT set_config('app.parent_id',$1,true)",
        &[&identity.parent_id],
    )
    .map_err(|_| Error::Unavailable)?;
    if tx
        .query_opt(
            "SELECT id FROM wonderwilds.parents WHERE id=$1::text::uuid",
            &[&identity.parent_id],
        )
        .map_err(|_| Error::Unavailable)?
        .is_none()
    {
        return Err(Error::Forbidden);
    }
    tx.query_one(
        "SELECT pg_advisory_xact_lock(718293, hashtext($1))",
        &[&identity.parent_id],
    )
    .map_err(|_| Error::Unavailable)?;
    if tx
        .query_opt(
            "SELECT id FROM wonderwilds.profiles WHERE id=$1::text::uuid AND parent_id=$2::text::uuid",
            &[&identity.profile_id, &identity.parent_id],
        )
        .map_err(|_| Error::Unavailable)?
        .is_none()
    {
        return Err(Error::Forbidden);
    }
    Ok(())
}

fn lock_profiles_ordered(
    tx: &mut Transaction<'_>,
    parent_id: &str,
    profile_ids: &BTreeSet<String>,
) -> Result<(), Error> {
    for profile_id in profile_ids {
        if tx
            .query_opt(
                "SELECT id FROM wonderwilds.profiles WHERE id=$1::text::uuid AND parent_id=$2::text::uuid FOR UPDATE",
                &[profile_id, &parent_id],
            )
            .map_err(|_| Error::Unavailable)?
            .is_none()
        {
            return Err(Error::Forbidden);
        }
    }
    Ok(())
}

fn load_link_state(
    tx: &mut Transaction<'_>,
    parent_id: &str,
) -> Result<(u64, Option<SwapState>, Option<RelayState>, RelayActivityMap), Error> {
    let row = tx
        .query_opt(
            "SELECT revision, swap_state, relay_state, relay_activities FROM wonderwilds.club_link_state WHERE parent_id=$1::text::uuid",
            &[&parent_id],
        )
        .map_err(|_| Error::Unavailable)?;
    match row {
        None => Ok((0, None, None, BTreeMap::new())),
        Some(row) => {
            let revision = row.get::<_, i64>(0) as u64;
            let swap: Option<SwapState> = row
                .get::<_, Option<Value>>(1)
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| Error::Unavailable)?;
            let relay: Option<RelayState> = row
                .get::<_, Option<Value>>(2)
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| Error::Unavailable)?;
            let activities: RelayActivityMap =
                serde_json::from_value(row.get::<_, Value>(3)).map_err(|_| Error::Unavailable)?;
            Ok((revision, swap, relay, activities))
        }
    }
}

fn save_link_state(
    tx: &mut Transaction<'_>,
    parent_id: &str,
    revision: u64,
    swap: Option<&SwapState>,
    relay: Option<&RelayState>,
    activities: &RelayActivityMap,
) -> Result<(), Error> {
    let swap_json = swap
        .map(serde_json::to_value)
        .transpose()
        .map_err(|_| Error::Unavailable)?;
    let relay_json = relay
        .map(serde_json::to_value)
        .transpose()
        .map_err(|_| Error::Unavailable)?;
    let activities_json = serde_json::to_value(activities).map_err(|_| Error::Unavailable)?;
    tx.execute(
        "INSERT INTO wonderwilds.club_link_state(parent_id, revision, swap_state, relay_state, relay_activities) \
         VALUES($1::text::uuid, $2, $3, $4, $5) \
         ON CONFLICT(parent_id) DO UPDATE SET revision=EXCLUDED.revision, swap_state=EXCLUDED.swap_state, relay_state=EXCLUDED.relay_state, relay_activities=EXCLUDED.relay_activities",
        &[
            &parent_id,
            &(revision as i64),
            &swap_json,
            &relay_json,
            &activities_json,
        ],
    )
    .map_err(|_| Error::Unavailable)?;
    Ok(())
}

fn load_learner_age_and_policy(
    tx: &mut Transaction<'_>,
    profile_id: &str,
) -> Result<(Option<u8>, MissionState), Error> {
    let row = tx
        .query_opt(
            "SELECT checkpoint FROM wonderwilds.mission_learning_progress WHERE profile_id=$1::text::uuid",
            &[&profile_id],
        )
        .map_err(|_| Error::Unavailable)?;
    let Some(row) = row else {
        return Ok((None, MissionState::default()));
    };
    let stored: Value = row.get(0);
    let unwrapped = match crate::persistence::unwrap(&stored, "mission-learning-storage-v2") {
        Ok(val) => val,
        Err(_) => return Ok((None, MissionState::default())),
    };
    let age = unwrapped
        .get("learnerAge")
        .and_then(|v| v.as_u64())
        .and_then(|v| u8::try_from(v).ok());
    let policy = unwrapped
        .get("policy")
        .cloned()
        .and_then(|v| serde_json::from_value::<MissionState>(v).ok())
        .unwrap_or_default();
    Ok((age, policy))
}

fn public_relay_activity(pending: &PendingRelayActivity) -> Result<Value, Error> {
    let generated = mission::practice_activity(&pending.skill_id, pending.seed, &pending.id)
        .map_err(|_| Error::Unavailable)?;
    let mut obj = serde_json::to_value(&generated.view).map_err(|_| Error::Unavailable)?;
    if let Some(map) = obj.as_object_mut() {
        map.insert("hintCount".into(), json!(pending.hint_count));
        map.insert("workedExample".into(), json!(pending.worked_example));
        if let Some(hint) = &pending.revealed_hint {
            map.insert("revealedHint".into(), json!(hint));
        }
        if let Some(feedback) = &pending.last_feedback {
            map.insert("lastFeedback".into(), feedback.clone());
        }
    }
    Ok(obj)
}

fn build_snapshot(
    tx: &mut Transaction<'_>,
    identity: &Identity,
    revision: u64,
    swap: Option<&SwapState>,
    relay: Option<&RelayState>,
    activities: &RelayActivityMap,
) -> Result<Value, Error> {
    let rows = tx
        .query(
            "SELECT p.id::text, p.display_name, EXISTS(SELECT 1 FROM wonderwilds.club_progress c WHERE c.profile_id=p.id) \
             FROM wonderwilds.profiles p WHERE p.parent_id=$1::text::uuid ORDER BY p.created_at, p.id",
            &[&identity.parent_id],
        )
        .map_err(|_| Error::Unavailable)?;
    let profiles: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let id: String = row.get(0);
            let display_name = row
                .get::<_, Option<String>>(1)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Player {}", index + 1));
            let adopted: bool = row.get(2);
            json!({
                "id": id,
                "displayName": display_name,
                "adopted": adopted,
            })
        })
        .collect();

    let receipts = tx
        .query(
            "SELECT swap_id, profile_a::text, profile_b::text, offer_a, offer_b \
             FROM wonderwilds.club_swap_receipts WHERE parent_id=$1::text::uuid \
             ORDER BY recorded_at DESC LIMIT 10",
            &[&identity.parent_id],
        )
        .map_err(|_| Error::Unavailable)?;
    let recent_swaps: Vec<Value> = receipts
        .iter()
        .map(|row| {
            json!({
                "swapId": row.get::<_, String>(0),
                "profileA": row.get::<_, String>(1),
                "profileB": row.get::<_, String>(2),
                "offerA": row.get::<_, Value>(3),
                "offerB": row.get::<_, Value>(4),
            })
        })
        .collect();

    let active_activity = activities
        .get(&identity.profile_id)
        .map(public_relay_activity)
        .transpose()?;

    let (learner_age, policy) = load_learner_age_and_policy(tx, &identity.profile_id)?;
    let next_skill =
        mission::select_for_age(&policy, learner_age, None, revision.saturating_add(1))
            .ok()
            .flatten();
    let curriculum_goal = next_skill.map(|skill| {
        json!({
            "learnerAge": learner_age,
            "skillId": skill.skill_id,
            "subject": skill.subject,
            "objective": skill.objective,
        })
    });

    Ok(json!({
        "schemaVersion": "1.0",
        "revision": revision,
        "selfProfileId": identity.profile_id,
        "householdProfiles": profiles,
        "swap": swap,
        "relay": relay,
        "activeRelayActivity": active_activity,
        "curriculumGoal": curriculum_goal,
        "recentSwaps": recent_swaps,
    }))
}

pub fn run_snapshot(connection: &str, identity: &Identity) -> Result<Value, Error> {
    let mut client = crate::db::connect(connection).map_err(|_| Error::Unavailable)?;
    let mut tx = client.transaction().map_err(|_| Error::Unavailable)?;
    setup_household_tx(&mut tx, identity)?;
    let (revision, swap, relay, activities) = load_link_state(&mut tx, &identity.parent_id)?;
    let response = build_snapshot(
        &mut tx,
        identity,
        revision,
        swap.as_ref(),
        relay.as_ref(),
        &activities,
    )?;
    tx.commit().map_err(|_| Error::Unavailable)?;
    Ok(response)
}

pub fn run_swap_command(
    connection: &str,
    identity: &Identity,
    request: &Value,
    presence: Option<&PresenceHub>,
) -> Result<Value, Error> {
    let (command_id, payload) = validate_command_envelope(request)?;
    let command: SwapCommand = serde_json::from_value(payload).map_err(|_| Error::InvalidInput)?;
    if let SwapCommand::Start { partner_profile_id } = &command
        && !is_valid_uuid(partner_profile_id)
    {
        return Err(Error::InvalidInput);
    }

    let def = definition()?;
    let mut client = crate::db::connect(connection).map_err(|_| Error::Unavailable)?;
    let mut tx = client.transaction().map_err(|_| Error::Unavailable)?;
    setup_household_tx(&mut tx, identity)?;
    let (revision, swap, relay, activities) = load_link_state(&mut tx, &identity.parent_id)?;

    let mut lock_set = BTreeSet::from([identity.profile_id.clone()]);
    if let Some(s) = &swap {
        for p in s.participants() {
            lock_set.insert(p.to_owned());
        }
    }
    if let SwapCommand::Start { partner_profile_id } = &command {
        lock_set.insert(partner_profile_id.clone());
    }
    lock_profiles_ordered(&mut tx, &identity.parent_id, &lock_set)?;
    crate::persistence::take_budget(&mut tx, &identity.profile_id, "link_cable")?;

    let (_, actor_club_opt) =
        load_profile_state(&mut tx, &identity.parent_id, &identity.profile_id)?;
    let actor_club = actor_club_opt.ok_or(Error::NotFound)?;

    let applied = link_cable::apply_swap(
        &def,
        swap.as_ref(),
        &identity.profile_id,
        command_id,
        &command,
        &actor_club,
    )
    .map_err(map_link_error)?;

    let mut swap_completed = false;
    if !applied.transfers.is_empty() {
        let completed_swap = applied.state.as_ref().ok_or(Error::Unavailable)?;
        let id_a = completed_swap.initiator_profile_id.clone();
        let id_b = completed_swap.partner_profile_id.clone();
        let (rev_a, club_a_opt) = load_profile_state(&mut tx, &identity.parent_id, &id_a)?;
        let (rev_b, club_b_opt) = load_profile_state(&mut tx, &identity.parent_id, &id_b)?;
        let mut club_a = club_a_opt.ok_or(Error::NotFound)?;
        let mut club_b = club_b_opt.ok_or(Error::NotFound)?;

        for transfer in &applied.transfers {
            if transfer.from_profile_id == id_a {
                link_cable::apply_swap_transfer(&def, &mut club_a, &mut club_b, &transfer.offer)
                    .map_err(map_link_error)?;
            } else {
                link_cable::apply_swap_transfer(&def, &mut club_b, &mut club_a, &transfer.offer)
                    .map_err(map_link_error)?;
            }
        }

        let effect = ClubEffect::Notice {
            title: "Link Cable swap complete!".into(),
            text: "Your treat or postcard swap succeeded. Swapped treats grant +50% friendship XP!"
                .into(),
        };
        save_profile_state_with_receipt(
            &mut tx,
            &identity.parent_id,
            &id_a,
            rev_a,
            &club_a,
            effect.clone(),
            &format!("swap:{}:{}", completed_swap.swap_id, id_a),
        )?;
        save_profile_state_with_receipt(
            &mut tx,
            &identity.parent_id,
            &id_b,
            rev_b,
            &club_b,
            effect,
            &format!("swap:{}:{}", completed_swap.swap_id, id_b),
        )?;

        let offer_a: &SwapOffer = completed_swap.offers.get(&id_a).ok_or(Error::Unavailable)?;
        let offer_b: &SwapOffer = completed_swap.offers.get(&id_b).ok_or(Error::Unavailable)?;
        tx.execute(
            "INSERT INTO wonderwilds.club_swap_receipts(parent_id, swap_id, profile_a, profile_b, offer_a, offer_b) \
             VALUES($1::text::uuid, $2, $3::text::uuid, $4::text::uuid, $5, $6) ON CONFLICT DO NOTHING",
            &[
                &identity.parent_id,
                &completed_swap.swap_id,
                &id_a,
                &id_b,
                &serde_json::to_value(offer_a).map_err(|_| Error::Unavailable)?,
                &serde_json::to_value(offer_b).map_err(|_| Error::Unavailable)?,
            ],
        )
        .map_err(|_| Error::Unavailable)?;
        swap_completed = true;
    }

    let next_revision = revision + 1;
    save_link_state(
        &mut tx,
        &identity.parent_id,
        next_revision,
        applied.state.as_ref(),
        relay.as_ref(),
        &activities,
    )?;

    let response = build_snapshot(
        &mut tx,
        identity,
        next_revision,
        applied.state.as_ref(),
        relay.as_ref(),
        &activities,
    )?;
    tx.commit().map_err(|_| Error::Unavailable)?;

    if swap_completed && let Some(hub) = presence {
        hub.notify_room(
            &identity.parent_id,
            MEADOW_ROOM,
            ServerMessage::SwapSignal {
                room: MEADOW_ROOM.to_owned(),
                profile_id: identity.profile_id.clone(),
                name: "Link Cable".to_owned(),
                action: PresenceSwapAction::Completed,
                kind: None,
                id: None,
            },
        );
    }

    Ok(response)
}

pub fn run_relay_command(
    connection: &str,
    identity: &Identity,
    request: &Value,
    presence: Option<&PresenceHub>,
) -> Result<Value, Error> {
    let (command_id, payload) = validate_command_envelope(request)?;
    let req: RelayRequest = serde_json::from_value(payload).map_err(|_| Error::InvalidInput)?;
    if let RelayRequest::StartCoop { partner_profile_id } = &req
        && !is_valid_uuid(partner_profile_id)
    {
        return Err(Error::InvalidInput);
    }

    let def = definition()?;
    let mut client = crate::db::connect(connection).map_err(|_| Error::Unavailable)?;
    let mut tx = client.transaction().map_err(|_| Error::Unavailable)?;
    setup_household_tx(&mut tx, identity)?;
    let (revision, swap, mut relay, mut activities) =
        load_link_state(&mut tx, &identity.parent_id)?;

    let mut lock_set = BTreeSet::from([identity.profile_id.clone()]);
    if let Some(r) = &relay {
        for p in &r.participants {
            lock_set.insert(p.clone());
        }
    }
    if let RelayRequest::StartCoop { partner_profile_id } = &req {
        lock_set.insert(partner_profile_id.clone());
    }
    lock_profiles_ordered(&mut tx, &identity.parent_id, &lock_set)?;
    crate::persistence::take_budget(&mut tx, &identity.profile_id, "link_cable")?;

    let mut relay_completed = false;
    match req {
        RelayRequest::StartCoop { partner_profile_id } => {
            relay = link_cable::apply_relay_command(
                relay.as_ref(),
                &identity.profile_id,
                command_id,
                &RelayCommand::StartCoop { partner_profile_id },
            )
            .map_err(map_link_error)?;
            activities.clear();
        }
        RelayRequest::StartSolo => {
            relay = link_cable::apply_relay_command(
                relay.as_ref(),
                &identity.profile_id,
                command_id,
                &RelayCommand::StartSolo,
            )
            .map_err(map_link_error)?;
            activities.clear();
        }
        RelayRequest::Cancel => {
            relay = link_cable::apply_relay_command(
                relay.as_ref(),
                &identity.profile_id,
                command_id,
                &RelayCommand::Cancel,
            )
            .map_err(map_link_error)?;
            activities.clear();
        }
        RelayRequest::BeginQuestion => {
            let active_relay = relay.as_ref().ok_or(Error::NotFound)?;
            if active_relay.completed || !active_relay.includes(&identity.profile_id) {
                return Err(Error::Forbidden);
            }
            if active_relay.player_done(&identity.profile_id) {
                return Err(Error::RevisionConflict);
            }
            // Idempotent retry: preserve an already-generated question for this relay step.
            if !activities.contains_key(&identity.profile_id) {
                let (learner_age, policy) =
                    load_learner_age_and_policy(&mut tx, &identity.profile_id)?;
                let seed = revision
                    .saturating_add(
                        active_relay
                            .completed_steps
                            .get(&identity.profile_id)
                            .copied()
                            .unwrap_or(0) as u64,
                    )
                    .saturating_add(1);
                let selected = mission::select_for_age(&policy, learner_age, None, seed)
                    .map_err(|_| Error::Unavailable)?
                    .ok_or(Error::NotFound)?;
                let activity_id =
                    format!("relay-{}-{}-{}", active_relay.relay_id, revision + 1, seed);
                // Verify generation succeeds before persisting.
                mission::practice_activity(&selected.skill_id, seed, &activity_id)
                    .map_err(|_| Error::Unavailable)?;
                activities.insert(
                    identity.profile_id.clone(),
                    PendingRelayActivity {
                        id: activity_id,
                        skill_id: selected.skill_id,
                        seed,
                        hint_count: 0,
                        worked_example: false,
                        revealed_hint: None,
                        last_feedback: None,
                    },
                );
            }
        }
        RelayRequest::RequestHint => {
            let pending = activities
                .get_mut(&identity.profile_id)
                .ok_or(Error::NotFound)?;
            let generated =
                mission::practice_activity(&pending.skill_id, pending.seed, &pending.id)
                    .map_err(|_| Error::Unavailable)?;
            let hint_index = usize::from(pending.hint_count);
            if let Some(hint) = generated.help(SupportKind::Hint, hint_index) {
                pending.hint_count = pending.hint_count.saturating_add(1).min(20);
                pending.revealed_hint = Some(hint);
            } else {
                pending.worked_example = true;
                pending.revealed_hint = generated
                    .help(SupportKind::WorkedExample, 0)
                    .or_else(|| Some(generated.explanation().to_owned()));
            }
        }
        RelayRequest::SubmitAnswer { answer } => {
            let active_relay = relay.as_mut().ok_or(Error::NotFound)?;
            if active_relay.completed || !active_relay.includes(&identity.profile_id) {
                return Err(Error::Forbidden);
            }
            let pending = activities
                .get_mut(&identity.profile_id)
                .ok_or(Error::NotFound)?;
            let generated =
                mission::practice_activity(&pending.skill_id, pending.seed, &pending.id)
                    .map_err(|_| Error::Unavailable)?;
            let support = Support {
                hint_count: pending.hint_count,
                worked_example: pending.worked_example,
                read_aloud: false,
            };
            let outcome = generated
                .assess(&answer, support)
                .map_err(|_| Error::InvalidInput)?;
            if outcome.correct {
                activities.remove(&identity.profile_id);
                relay_completed = link_cable::record_relay_step(active_relay, &identity.profile_id)
                    .map_err(map_link_error)?;
            } else {
                pending.last_feedback = Some(json!({
                    "result": "incorrect",
                    "message": "Not quite yet — try again or ask for a hint!",
                    "explanation": generated.explanation(),
                }));
            }
        }
        RelayRequest::ContinueSupported => {
            // Kid-friendly supported learning route: after requesting a hint/example,
            // players can always complete the relay step together with guidance.
            let active_relay = relay.as_mut().ok_or(Error::NotFound)?;
            if active_relay.completed || !active_relay.includes(&identity.profile_id) {
                return Err(Error::Forbidden);
            }
            let pending = activities
                .get(&identity.profile_id)
                .ok_or(Error::NotFound)?;
            if pending.hint_count == 0 && !pending.worked_example {
                return Err(Error::InvalidInput);
            }
            activities.remove(&identity.profile_id);
            relay_completed = link_cable::record_relay_step(active_relay, &identity.profile_id)
                .map_err(map_link_error)?;
        }
    }

    if relay_completed && let Some(done_relay) = &relay {
        let mode = done_relay.mode.unwrap_or(RelayMode::Coop);
        for participant_id in &done_relay.participants {
            let (rev, club_opt) = load_profile_state(&mut tx, &identity.parent_id, participant_id)?;
            if let Some(mut club_state) = club_opt {
                let effect = link_cable::award_relay_keepsake(&def, &mut club_state, mode)
                    .map_err(|_| Error::Unavailable)?;
                save_profile_state_with_receipt(
                    &mut tx,
                    &identity.parent_id,
                    participant_id,
                    rev,
                    &club_state,
                    effect,
                    &format!("relay:{}:{}", done_relay.relay_id, participant_id),
                )?;
            }
        }
    }

    let next_revision = revision + 1;
    save_link_state(
        &mut tx,
        &identity.parent_id,
        next_revision,
        swap.as_ref(),
        relay.as_ref(),
        &activities,
    )?;

    let response = build_snapshot(
        &mut tx,
        identity,
        next_revision,
        swap.as_ref(),
        relay.as_ref(),
        &activities,
    )?;
    tx.commit().map_err(|_| Error::Unavailable)?;

    if relay_completed && let Some(hub) = presence {
        hub.notify_room(
            &identity.parent_id,
            MEADOW_ROOM,
            ServerMessage::RelaySignal {
                room: MEADOW_ROOM.to_owned(),
                profile_id: identity.profile_id.clone(),
                name: "Rescue Relay".to_owned(),
                action: PresenceRelayAction::Completed,
            },
        );
    }

    Ok(response)
}

async fn run_http<F>(
    state: AppState,
    headers: HeaderMap,
    is_mutation: bool,
    f: F,
) -> Result<Json<Value>, Error>
where
    F: FnOnce(&str, &Identity, &PresenceHub) -> Result<Value, Error> + Send + 'static,
{
    let permit = state
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::RateLimited)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::Unavailable)?
            .as_secs();
        let identity = state.auth.authenticate(&headers, is_mutation, now)?;
        let conn = state
            .club_repository
            .connection()
            .ok_or(Error::Unavailable)?;
        f(conn, &identity, &state.presence).map(Json)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

pub(crate) async fn snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, Error> {
    run_http(state, headers, false, |conn, identity, _| {
        run_snapshot(conn, identity)
    })
    .await
}

pub(crate) async fn swap(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Error> {
    let payload = body.map_err(|_| Error::InvalidInput)?.0;
    run_http(state, headers, true, move |conn, identity, presence| {
        run_swap_command(conn, identity, &payload, Some(presence))
    })
    .await
}

pub(crate) async fn relay(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, Error> {
    let payload = body.map_err(|_| Error::InvalidInput)?.0;
    run_http(state, headers, true, move |conn, identity, presence| {
        run_relay_command(conn, identity, &payload, Some(presence))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::repository::Repository as ClubRepository;
    use postgres::NoTls;

    #[test]
    #[ignore = "requires disposable PostgreSQL via scripts/check-postgres.sh"]
    fn postgres_link_cable_swaps_traded_xp_and_age_adapted_relay() {
        let url = std::env::var("WW_GAME_TEST_DATABASE_URL")
            .or_else(|_| std::env::var("WONDERWILDS_DATABASE_URL"))
            .expect("database URL set");
        let mut client = postgres::Client::connect(&url, NoTls).expect("connect");

        let parent_a = "70000000-0000-0000-0000-000000000001";
        let parent_b = "70000000-0000-0000-0000-000000000002";
        let prof_a1 = "70000000-0000-0000-0000-000000000011";
        let prof_a2 = "70000000-0000-0000-0000-000000000012";
        let prof_b1 = "70000000-0000-0000-0000-000000000021";

        client
            .batch_execute(&format!(
                "INSERT INTO wonderwilds.parents(id,identity_issuer,identity_subject) VALUES \
                 ('{parent_a}','test','link-a'),('{parent_b}','test','link-b') ON CONFLICT DO NOTHING; \
                 INSERT INTO wonderwilds.profiles(id,parent_id,ability_band,display_name) VALUES \
                 ('{prof_a1}','{parent_a}','beginning','Rowan'), \
                 ('{prof_a2}','{parent_a}','growing','Fern'), \
                 ('{prof_b1}','{parent_b}','beginning','Outsider') ON CONFLICT DO NOTHING;"
            ))
            .expect("seed household");

        let id_a1 = Identity {
            parent_id: parent_a.into(),
            profile_id: prof_a1.into(),
            session_id: "sess-a1".into(),
        };
        let id_a2 = Identity {
            parent_id: parent_a.into(),
            profile_id: prof_a2.into(),
            session_id: "sess-a2".into(),
        };

        // Adopt club for both household profiles.
        let club_repo = ClubRepository::new(Some(url.clone()));
        let adopt_req = |cmd_id: &str| json!({"schemaVersion":"1.0","commandId":cmd_id,"expectedRevision":0,"payload":{"type":"adopt"}});
        club_repo.run(&id_a1, Some(&adopt_req("adopt-a1"))).unwrap();
        club_repo.run(&id_a2, Some(&adopt_req("adopt-a2"))).unwrap();

        // Give Rowan a sunberry treat in ClubState so Rowan can offer a treat.
        {
            let mut tx = client.transaction().unwrap();
            setup_household_tx(&mut tx, &id_a1).unwrap();
            let (rev, state_opt) = load_profile_state(&mut tx, parent_a, prof_a1).unwrap();
            let mut state = state_opt.unwrap();
            state.gifts.insert("sunberry".into(), 1);
            save_profile_state_with_receipt(
                &mut tx,
                parent_a,
                prof_a1,
                rev,
                &state,
                ClubEffect::Notice {
                    title: "Seed".into(),
                    text: "Seeded sunberry".into(),
                },
                "seed-sunberry",
            )
            .unwrap();
            tx.commit().unwrap();
        }

        // Cross-household swap attempt MUST be rejected by RLS / ownership check!
        let cross_res = run_swap_command(
            &url,
            &id_a1,
            &json!({"commandId":"cross-1","payload":{"type":"start","partnerProfileId":prof_b1}}),
            None,
        );
        assert!(cross_res.is_err());

        // Household swap: Rowan offers sunberry treat, Fern offers meadow postcard, both confirm.
        run_swap_command(
            &url,
            &id_a1,
            &json!({"commandId":"swap-1","payload":{"type":"start","partnerProfileId":prof_a2}}),
            None,
        )
        .unwrap();
        run_swap_command(
            &url,
            &id_a1,
            &json!({"commandId":"swap-o1","payload":{"type":"offer","kind":"treat","id":"sunberry"}}),
            None,
        )
        .unwrap();
        let offers_snap = run_swap_command(
            &url,
            &id_a2,
            &json!({"commandId":"swap-o2","payload":{"type":"offer","kind":"postcard","id":"meadow"}}),
            None,
        )
        .unwrap();
        let expected_offers = offers_snap["swap"]["offers"].clone();
        run_swap_command(
            &url,
            &id_a1,
            &json!({"commandId":"swap-c1","payload":{"type":"confirm","expectedOffers":expected_offers}}),
            None,
        )
        .unwrap();
        let done_snap = run_swap_command(
            &url,
            &id_a2,
            &json!({"commandId":"swap-c2","payload":{"type":"confirm","expectedOffers":expected_offers}}),
            None,
        )
        .unwrap();
        assert_eq!(done_snap["swap"]["completed"], true);
        assert_eq!(done_snap["recentSwaps"].as_array().unwrap().len(), 1);

        // Fern's ClubSnapshot now has sunberry in tradedItems and can feed it for +50% XP!
        let fern_club = club_repo.run(&id_a2, None).unwrap();
        assert_eq!(fern_club["club"]["tradedItems"]["sunberry"], 1);
        let fern_rev = fern_club["revision"].as_u64().unwrap();
        let fed = club_repo
            .run(
                &id_a2,
                Some(&json!({
                    "schemaVersion":"1.0",
                    "commandId":"feed-traded-1",
                    "expectedRevision":fern_rev,
                    "payload":{"type":"feed","item_id":"sunberry","friend_id":"pip"}
                })),
            )
            .unwrap();
        // Pip loves sunberry (village): 8 -> 12 (fav) -> 18 (+50% traded bonus).
        assert_eq!(fed["effect"]["growth"]["xp"], 18);

        // 2-Player Rescue Relay (supported route works after hint, unlocks relay_guardian form).
        run_relay_command(
            &url,
            &id_a1,
            &json!({"commandId":"relay-1","payload":{"type":"start_coop","partnerProfileId":prof_a2}}),
            None,
        )
        .unwrap();
        for (actor, prefix) in [(&id_a1, "a1"), (&id_a2, "a2")] {
            let q = run_relay_command(
                &url,
                actor,
                &json!({"commandId":format!("{prefix}-bq"),"payload":{"type":"begin_question"}}),
                None,
            )
            .unwrap();
            assert!(q["activeRelayActivity"]["id"].is_string());
            run_relay_command(
                &url,
                actor,
                &json!({"commandId":format!("{prefix}-hint"),"payload":{"type":"request_hint"}}),
                None,
            )
            .unwrap();
            run_relay_command(
                &url,
                actor,
                &json!({"commandId":format!("{prefix}-sup"),"payload":{"type":"continue_supported"}}),
                None,
            )
            .unwrap();
        }
        // Club and Link Cable commands share the renewable per-profile minute
        // budget; exact Club receipt replays remain free.
        for kind in ["club", "link_cable"] {
            client
                .execute(
                    "INSERT INTO wonderwilds.command_windows(profile_id,kind,window_minute,commands) \
                     VALUES($1::text::uuid,$2,floor(extract(epoch FROM clock_timestamp())/60)::bigint,4096) \
                     ON CONFLICT(profile_id,kind) DO UPDATE SET window_minute=EXCLUDED.window_minute,commands=4096",
                    &[&prof_a1, &kind],
                )
                .unwrap();
        }
        let adopted_a1 = club_repo.run(&id_a1, Some(&adopt_req("adopt-a1"))).unwrap();
        assert_eq!(adopted_a1["revision"], 1);
        let rowan_rev = club_repo.run(&id_a1, None).unwrap()["revision"].clone();
        assert_eq!(
            club_repo.run(
                &id_a1,
                Some(&json!({
                    "schemaVersion":"1.0",
                    "commandId":"club-over-budget",
                    "expectedRevision":rowan_rev,
                    "payload":{"type":"feed","item_id":"sunberry","friend_id":"pip"}
                })),
            ),
            Err(Error::RateLimited)
        );
        assert_eq!(
            run_swap_command(
                &url,
                &id_a1,
                &json!({"commandId":"swap-over-budget","payload":{"type":"start","partnerProfileId":prof_a2}}),
                None,
            ),
            Err(Error::RateLimited)
        );
        assert_eq!(
            run_relay_command(
                &url,
                &id_a1,
                &json!({"commandId":"relay-over-budget","payload":{"type":"start_solo"}}),
                None,
            ),
            Err(Error::RateLimited)
        );
        client
            .execute(
                "UPDATE wonderwilds.command_windows SET window_minute=window_minute-1 WHERE profile_id=$1::text::uuid",
                &[&prof_a1],
            )
            .unwrap();

        let rowan_club = club_repo.run(&id_a1, None).unwrap();
        assert!(
            rowan_club["club"]["relayBadges"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == link_cable::RELAY_BADGE_ID)
        );
        assert!(
            rowan_club["club"]["unlockedForms"]["pip"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == link_cable::COOP_FORM_ID)
        );
    }
}
