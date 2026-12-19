//! Safe Link Cable domain logic: no-free-text treat/postcard swaps, +50%
//! traded-treat XP boost, and 2-player (plus solo fallback) Rescue Relay.
//!
//! Pure deterministic Rust with no HTTP, database, or browser dependencies.
use super::{
    ClubDefinition, ClubEffect, ClubError, ClubState, collectible_items, grow, social, xp_cap,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const LINK_CABLE_RULES_VERSION: &str = "link-cable-1";
pub const RELAY_BADGE_ID: &str = "friendship_relay_patch";
pub const SOLO_RELAY_BADGE_ID: &str = "solo_relay_patch";
pub const RELAY_KEEPSAKE_ID: &str = "relay_keepsake";
pub const COOP_FORM_ID: &str = "relay_guardian";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapKind {
    Treat,
    Postcard,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SwapOffer {
    pub kind: SwapKind,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SwapState {
    pub swap_id: String,
    pub initiator_profile_id: String,
    pub partner_profile_id: String,
    #[serde(default)]
    pub offers: BTreeMap<String, SwapOffer>,
    #[serde(default)]
    pub confirmed_profile_ids: BTreeSet<String>,
    #[serde(default)]
    pub completed: bool,
}

impl SwapState {
    pub fn participants(&self) -> [&str; 2] {
        [&self.initiator_profile_id, &self.partner_profile_id]
    }

    pub fn includes(&self, profile_id: &str) -> bool {
        self.initiator_profile_id == profile_id || self.partner_profile_id == profile_id
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SwapCommand {
    Start {
        #[serde(rename = "partnerProfileId")]
        partner_profile_id: String,
    },
    Offer {
        kind: SwapKind,
        id: String,
    },
    Confirm {
        #[serde(rename = "expectedOffers")]
        expected_offers: BTreeMap<String, SwapOffer>,
    },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwapTransfer {
    pub from_profile_id: String,
    pub to_profile_id: String,
    pub offer: SwapOffer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwapApplied {
    pub state: Option<SwapState>,
    pub transfers: Vec<SwapTransfer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayMode {
    Coop,
    Solo,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RelayState {
    pub relay_id: String,
    pub mode: Option<RelayMode>,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub completed_steps: BTreeMap<String, u32>,
    #[serde(default)]
    pub completed: bool,
}

impl RelayState {
    pub fn includes(&self, profile_id: &str) -> bool {
        self.participants.iter().any(|id| id == profile_id)
    }

    pub fn target_steps_per_player(&self) -> u32 {
        relay_target_steps(self.mode.unwrap_or(RelayMode::Coop))
    }

    pub fn player_done(&self, profile_id: &str) -> bool {
        self.completed_steps.get(profile_id).copied().unwrap_or(0) >= self.target_steps_per_player()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RelayCommand {
    StartCoop {
        #[serde(rename = "partnerProfileId")]
        partner_profile_id: String,
    },
    StartSolo,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCableError {
    Invalid,
    Forbidden,
    Conflict,
}

/// Returns whether the player currently holds at least one swapped copy of `item_id`.
pub fn is_traded_item(state: &ClubState, item_id: &str) -> bool {
    state.traded_items.get(item_id).copied().unwrap_or(0) > 0
}

/// Applies the +50% Traded-XP Boost when gifting a treat received via Link Cable.
pub fn apply_traded_xp_bonus(base_xp: u32, traded: bool) -> u32 {
    if traded {
        base_xp.saturating_add(base_xp / 2)
    } else {
        base_xp
    }
}

/// Consumes one traded treat charge when a traded item is gifted to a companion.
pub fn consume_traded_item(state: &mut ClubState, item_id: &str) -> bool {
    let Some(count) = state.traded_items.get_mut(item_id) else {
        return false;
    };
    if *count == 0 {
        state.traded_items.remove(item_id);
        return false;
    }
    *count -= 1;
    if *count == 0 {
        state.traded_items.remove(item_id);
    }
    true
}

/// Validates a structured no-free-text swap offer against authored club content
/// and the offering player's authoritative ClubState.
pub fn validate_offer(
    def: &ClubDefinition,
    actor_state: &ClubState,
    offer: &SwapOffer,
) -> Result<(), LinkCableError> {
    if offer.id.is_empty() || offer.id.len() > 64 {
        return Err(LinkCableError::Invalid);
    }
    match offer.kind {
        SwapKind::Treat => {
            if !collectible_items(def).contains(&offer.id) {
                return Err(LinkCableError::Invalid);
            }
            if actor_state.gifts.get(&offer.id).copied().unwrap_or(0) == 0 {
                return Err(LinkCableError::Forbidden);
            }
            Ok(())
        }
        SwapKind::Postcard => {
            if !def.scenes.contains_key(&offer.id) {
                return Err(LinkCableError::Invalid);
            }
            Ok(())
        }
    }
}

pub fn validate_swap_state(def: &ClubDefinition, s: &SwapState) -> Result<(), LinkCableError> {
    let valid_id = |id: &str| !id.is_empty() && id.len() <= 120;
    if !valid_id(&s.swap_id)
        || !valid_id(&s.initiator_profile_id)
        || !valid_id(&s.partner_profile_id)
        || s.initiator_profile_id == s.partner_profile_id
        || s.offers.len() > 2
        || s.confirmed_profile_ids.len() > 2
        || s.offers.keys().any(|p| !s.includes(p))
        || s.confirmed_profile_ids
            .iter()
            .any(|p| !s.offers.contains_key(p))
        || (s.completed && (s.offers.len() != 2 || s.confirmed_profile_ids.len() != 2))
    {
        return Err(LinkCableError::Invalid);
    }
    let collectibles = collectible_items(def);
    for offer in s.offers.values() {
        let ok = match offer.kind {
            SwapKind::Treat => collectibles.contains(&offer.id),
            SwapKind::Postcard => def.scenes.contains_key(&offer.id),
        };
        if !ok {
            return Err(LinkCableError::Invalid);
        }
    }
    Ok(())
}

/// Applies an actor-bound structured swap command with explicit two-party confirmation.
pub fn apply_swap(
    def: &ClubDefinition,
    current: Option<&SwapState>,
    actor: &str,
    command_id: &str,
    command: &SwapCommand,
    actor_state: &ClubState,
) -> Result<SwapApplied, LinkCableError> {
    if let SwapCommand::Start { partner_profile_id } = command {
        if current.is_some_and(|s| !s.completed) {
            return Err(LinkCableError::Conflict);
        }
        if actor.is_empty()
            || partner_profile_id.is_empty()
            || actor == partner_profile_id
            || command_id.is_empty()
            || command_id.len() > 120
        {
            return Err(LinkCableError::Invalid);
        }
        return Ok(SwapApplied {
            state: Some(SwapState {
                swap_id: command_id.to_owned(),
                initiator_profile_id: actor.to_owned(),
                partner_profile_id: partner_profile_id.clone(),
                offers: BTreeMap::new(),
                confirmed_profile_ids: BTreeSet::new(),
                completed: false,
            }),
            transfers: Vec::new(),
        });
    }

    let mut s = current.cloned().ok_or(LinkCableError::Conflict)?;
    validate_swap_state(def, &s)?;
    if !s.includes(actor) {
        return Err(LinkCableError::Forbidden);
    }

    match command {
        SwapCommand::Start { .. } => unreachable!(),
        SwapCommand::Cancel => Ok(SwapApplied {
            state: None,
            transfers: Vec::new(),
        }),
        SwapCommand::Offer { kind, id } => {
            if s.completed {
                return Err(LinkCableError::Conflict);
            }
            let offer = SwapOffer {
                kind: *kind,
                id: id.clone(),
            };
            validate_offer(def, actor_state, &offer)?;
            s.offers.insert(actor.to_owned(), offer);
            // Any change to either offer resets confirmations so both players
            // explicitly review and confirm the exact final swap.
            s.confirmed_profile_ids.clear();
            Ok(SwapApplied {
                state: Some(s),
                transfers: Vec::new(),
            })
        }
        SwapCommand::Confirm { expected_offers } => {
            if s.completed || s.offers.len() != 2 || expected_offers != &s.offers {
                return Err(LinkCableError::Conflict);
            }
            let own_offer = s.offers.get(actor).ok_or(LinkCableError::Conflict)?;
            validate_offer(def, actor_state, own_offer)?;
            s.confirmed_profile_ids.insert(actor.to_owned());
            let mut transfers = Vec::new();
            if s.confirmed_profile_ids.len() == 2 {
                let offer_init = s
                    .offers
                    .get(&s.initiator_profile_id)
                    .ok_or(LinkCableError::Conflict)?
                    .clone();
                let offer_partner = s
                    .offers
                    .get(&s.partner_profile_id)
                    .ok_or(LinkCableError::Conflict)?
                    .clone();
                transfers.push(SwapTransfer {
                    from_profile_id: s.initiator_profile_id.clone(),
                    to_profile_id: s.partner_profile_id.clone(),
                    offer: offer_init,
                });
                transfers.push(SwapTransfer {
                    from_profile_id: s.partner_profile_id.clone(),
                    to_profile_id: s.initiator_profile_id.clone(),
                    offer: offer_partner,
                });
                s.completed = true;
            }
            Ok(SwapApplied {
                state: Some(s),
                transfers,
            })
        }
    }
}

/// Applies one direction of a confirmed swap onto both players' authoritative ClubState.
/// Treats transfer 1-for-1 and mark the received treat for the +50% Traded-XP Boost.
/// Postcards stamp a copy into the receiver's curios without removing the giver's.
pub fn apply_swap_transfer(
    def: &ClubDefinition,
    giver: &mut ClubState,
    receiver: &mut ClubState,
    offer: &SwapOffer,
) -> Result<(), LinkCableError> {
    validate_offer(def, giver, offer)?;
    match offer.kind {
        SwapKind::Treat => {
            let entry = giver.gifts.entry(offer.id.clone()).or_insert(0);
            if *entry == 0 {
                return Err(LinkCableError::Forbidden);
            }
            *entry -= 1;
            let remaining = *entry;
            if let Some(traded) = giver.traded_items.get_mut(&offer.id) {
                if *traded > remaining {
                    *traded = remaining;
                }
                if *traded == 0 {
                    giver.traded_items.remove(&offer.id);
                }
            }
            let recv_entry = receiver.gifts.entry(offer.id.clone()).or_insert(0);
            *recv_entry = recv_entry.saturating_add(1).min(9999);
            receiver.discovered.insert(offer.id.clone());
            social::record_traded_item(receiver, &offer.id, 1);
            Ok(())
        }
        SwapKind::Postcard => {
            let postcard_key = format!("postcard:{}", offer.id);
            receiver.curios.insert(postcard_key.clone());
            social::record_traded_item(receiver, &postcard_key, 1);
            Ok(())
        }
    }
}

pub fn relay_target_steps(mode: RelayMode) -> u32 {
    match mode {
        RelayMode::Coop => 1,
        RelayMode::Solo => 2,
    }
}

pub fn apply_relay_command(
    current: Option<&RelayState>,
    actor: &str,
    command_id: &str,
    command: &RelayCommand,
) -> Result<Option<RelayState>, LinkCableError> {
    match command {
        RelayCommand::StartCoop { partner_profile_id } => {
            if current.is_some_and(|r| !r.completed) {
                return Err(LinkCableError::Conflict);
            }
            if actor.is_empty()
                || partner_profile_id.is_empty()
                || actor == partner_profile_id
                || command_id.is_empty()
                || command_id.len() > 120
            {
                return Err(LinkCableError::Invalid);
            }
            let mut completed_steps = BTreeMap::new();
            completed_steps.insert(actor.to_owned(), 0);
            completed_steps.insert(partner_profile_id.clone(), 0);
            Ok(Some(RelayState {
                relay_id: command_id.to_owned(),
                mode: Some(RelayMode::Coop),
                participants: vec![actor.to_owned(), partner_profile_id.clone()],
                completed_steps,
                completed: false,
            }))
        }
        RelayCommand::StartSolo => {
            if current.is_some_and(|r| !r.completed) {
                return Err(LinkCableError::Conflict);
            }
            if actor.is_empty() || command_id.is_empty() || command_id.len() > 120 {
                return Err(LinkCableError::Invalid);
            }
            let mut completed_steps = BTreeMap::new();
            completed_steps.insert(actor.to_owned(), 0);
            Ok(Some(RelayState {
                relay_id: command_id.to_owned(),
                mode: Some(RelayMode::Solo),
                participants: vec![actor.to_owned()],
                completed_steps,
                completed: false,
            }))
        }
        RelayCommand::Cancel => {
            let state = current.ok_or(LinkCableError::Conflict)?;
            if !state.includes(actor) {
                return Err(LinkCableError::Forbidden);
            }
            Ok(None)
        }
    }
}

/// Records one server-assessed Rescue Relay learning completion for `actor`.
/// Returns `Ok(true)` on the exact transition that completes the relay.
pub fn record_relay_step(state: &mut RelayState, actor: &str) -> Result<bool, LinkCableError> {
    if state.completed {
        return Err(LinkCableError::Conflict);
    }
    if !state.includes(actor) {
        return Err(LinkCableError::Forbidden);
    }
    let target = state.target_steps_per_player();
    let count = state.completed_steps.entry(actor.to_owned()).or_insert(0);
    if *count >= target {
        return Err(LinkCableError::Conflict);
    }
    *count += 1;
    let all_done = state
        .participants
        .iter()
        .all(|p| state.completed_steps.get(p).copied().unwrap_or(0) >= target);
    if all_done {
        state.completed = true;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Awards the Friendship Relay Patch / Solo Relay Patch, Co-op Keepsake,
/// unlocks the special `relay_guardian` companion form, and grants friendship XP.
pub fn award_relay_keepsake(
    def: &ClubDefinition,
    state: &mut ClubState,
    mode: RelayMode,
) -> Result<ClubEffect, ClubError> {
    let badge_id = match mode {
        RelayMode::Coop => RELAY_BADGE_ID,
        RelayMode::Solo => SOLO_RELAY_BADGE_ID,
    };
    social::record_relay_badge(state, badge_id);
    state.curios.insert(RELAY_KEEPSAKE_ID.to_owned());
    let active = state.active_friend.clone();
    state
        .unlocked_forms
        .entry(active.clone())
        .or_default()
        .insert(COOP_FORM_ID.to_owned());

    let companion = def
        .companions
        .get(&active)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing friend {active}")))?;
    let total = *state.friends.get(&active).unwrap_or(&0);
    let earned = def.gift_xp.min(xp_cap(def).saturating_sub(total));
    let growth = grow(def, state, earned, &active)?;
    let title = match mode {
        RelayMode::Coop => "Friendship Relay Patch earned!".to_owned(),
        RelayMode::Solo => "Solo Rescue Relay Patch earned!".to_owned(),
    };
    let text = match mode {
        RelayMode::Coop => format!(
            "Both explorers completed their age-adapted Rescue Relay questions! {} unlocked the Relay Guardian form.",
            companion.name
        ),
        RelayMode::Solo => format!(
            "You completed both Solo Rescue Relay questions! {} unlocked the Relay Guardian form.",
            companion.name
        ),
    };
    Ok(ClubEffect::Reward {
        speaker: companion.name.clone(),
        title,
        text,
        portrait: companion.art.clone(),
        item: None,
        patch: Some(badge_id.to_owned()),
        joined: None,
        gift: None,
        quest: None,
        finale: false,
        training: false,
        collected: None,
        growth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{self, ClubCommand, forms};

    fn sample_def() -> ClubDefinition {
        let mut def: ClubDefinition = serde_json::from_str(
            r#"{
              "version": "1.0.0",
              "startScene": "village",
              "starterFriend": "pip",
              "patchItem": "badge",
              "pickupXp": 2,
              "giftXp": 8,
              "levelXp": [0, 20, 48, 84],
              "stages": [{"level": 1, "name": "Rookie"}, {"level": 2, "name": "Scout"}],
              "companions": {
                "pip": {"id": "pip", "name": "Pip", "type": "Grove", "home": "village", "description": "d", "ability": "a", "hint": "h"},
                "mochi": {"id": "mochi", "name": "Mochi", "type": "Dream", "home": "meadow", "description": "d", "ability": "a", "hint": "h"}
              },
              "items": {
                "sunberry": {"id": "sunberry", "name": "Sunberry", "description": "sweet", "area": "village"},
                "moonflower": {"id": "moonflower", "name": "Moonflower", "description": "glow", "area": "meadow"},
                "badge": {"id": "badge", "name": "Badge", "description": "patch"}
              },
              "training": {"xp": 10, "title": "Practice"},
              "scenes": {
                "village": {"id": "village", "name": "Clover Village", "region": "Valley", "spawn": [10, 10], "entities": [{"id": "b1", "kind": "item", "x": 10, "y": 10, "item": "sunberry"}]},
                "meadow": {"id": "meadow", "name": "Honeybell Meadow", "region": "Valley", "spawn": [10, 10], "entities": [{"id": "m1", "kind": "item", "x": 10, "y": 10, "item": "moonflower"}]}
              },
              "missions": [
                {"id": "q1", "kind": "errand", "order": 1, "title": "Q1", "area": "village", "resident": "rowan", "description": "d", "steps": ["s1"], "dialogue": {"intro": "o", "progress": "p", "completeTitle": "Done", "complete": "c", "after": "a"}, "reward": {"xp": 10, "patch": "p1"}}
              ]
            }"#,
        )
        .expect("valid sample def");
        def.starter_choices = vec!["pip".into(), "mochi".into()];
        def
    }

    #[test]
    fn traded_treat_grants_50_percent_bonus_xp_and_consumes_traded_charge() {
        let def = sample_def();
        let mut state = club::adopt(&def);
        state.gifts.insert("moonflower".into(), 2);
        social::record_traded_item(&mut state, "moonflower", 1);

        // First feed uses the traded moonflower: base 8 -> +50% = 12 XP.
        let out1 = club::apply(
            &def,
            &state,
            &ClubCommand::Feed {
                item_id: "moonflower".into(),
                friend_id: Some("pip".into()),
            },
        )
        .expect("feed traded treat");
        assert_eq!(out1.state.friends["pip"], 12);
        assert_eq!(out1.state.traded_items.get("moonflower"), None);
        if let ClubEffect::Reward { growth, text, .. } = out1.effect {
            assert_eq!(growth.xp, 12);
            assert!(text.contains("+50%"));
        } else {
            panic!("expected reward effect");
        }

        // Second feed uses the normal moonflower: base 8 XP.
        let out2 = club::apply(
            &def,
            &out1.state,
            &ClubCommand::Feed {
                item_id: "moonflower".into(),
                friend_id: Some("pip".into()),
            },
        )
        .expect("feed normal treat");
        assert_eq!(out2.state.friends["pip"], 20);

        // Favorite + traded stacks cleanly: Pip loves sunberry (village): 8 -> 12 (fav) -> 18 (+50% traded).
        let mut fav_state = club::adopt(&def);
        fav_state.gifts.insert("sunberry".into(), 1);
        social::record_traded_item(&mut fav_state, "sunberry", 1);
        let out_fav = club::apply(
            &def,
            &fav_state,
            &ClubCommand::Feed {
                item_id: "sunberry".into(),
                friend_id: Some("pip".into()),
            },
        )
        .expect("feed traded favorite");
        assert_eq!(out_fav.state.friends["pip"], 18);
    }

    #[test]
    fn two_party_swap_requires_both_confirmations_and_transfers_items_safely() {
        let def = sample_def();
        let mut alice = club::adopt(&def);
        alice.gifts.insert("sunberry".into(), 1);
        let mut bob = club::adopt(&def);
        bob.gifts.insert("moonflower".into(), 1);

        // Self-swap rejected.
        assert_eq!(
            apply_swap(
                &def,
                None,
                "alice",
                "s0",
                &SwapCommand::Start {
                    partner_profile_id: "alice".into()
                },
                &alice,
            ),
            Err(LinkCableError::Invalid)
        );

        let started = apply_swap(
            &def,
            None,
            "alice",
            "swap-1",
            &SwapCommand::Start {
                partner_profile_id: "bob".into(),
            },
            &alice,
        )
        .unwrap()
        .state;

        // Unknown / unowned treat rejected.
        assert_eq!(
            apply_swap(
                &def,
                started.as_ref(),
                "alice",
                "o0",
                &SwapCommand::Offer {
                    kind: SwapKind::Treat,
                    id: "moonflower".into(),
                },
                &alice,
            ),
            Err(LinkCableError::Forbidden)
        );

        let s1 = apply_swap(
            &def,
            started.as_ref(),
            "alice",
            "o1",
            &SwapCommand::Offer {
                kind: SwapKind::Treat,
                id: "sunberry".into(),
            },
            &alice,
        )
        .unwrap()
        .state;

        let s2 = apply_swap(
            &def,
            s1.as_ref(),
            "bob",
            "o2",
            &SwapCommand::Offer {
                kind: SwapKind::Treat,
                id: "moonflower".into(),
            },
            &bob,
        )
        .unwrap()
        .state;

        let s2_offers = s2.as_ref().unwrap().offers.clone();
        // Alice confirms first -> no transfers yet.
        let c1 = apply_swap(
            &def,
            s2.as_ref(),
            "alice",
            "c1",
            &SwapCommand::Confirm {
                expected_offers: s2_offers.clone(),
            },
            &alice,
        )
        .unwrap();
        assert!(c1.transfers.is_empty());

        // Bob changing his offer clears Alice's confirmation and rejects stale confirmations!
        let s3 = apply_swap(
            &def,
            c1.state.as_ref(),
            "bob",
            "o3",
            &SwapCommand::Offer {
                kind: SwapKind::Postcard,
                id: "meadow".into(),
            },
            &bob,
        )
        .unwrap()
        .state
        .unwrap();
        assert!(s3.confirmed_profile_ids.is_empty());
        assert_eq!(
            apply_swap(
                &def,
                Some(&s3),
                "alice",
                "c-stale",
                &SwapCommand::Confirm {
                    expected_offers: s2_offers,
                },
                &alice,
            ),
            Err(LinkCableError::Conflict)
        );

        // Both confirm final offers (Alice gives sunberry treat, Bob gives meadow postcard).
        let final_offers = s3.offers.clone();
        let c2 = apply_swap(
            &def,
            Some(&s3),
            "alice",
            "c2",
            &SwapCommand::Confirm {
                expected_offers: final_offers.clone(),
            },
            &alice,
        )
        .unwrap();
        assert!(c2.transfers.is_empty());
        let c3 = apply_swap(
            &def,
            c2.state.as_ref(),
            "bob",
            "c3",
            &SwapCommand::Confirm {
                expected_offers: final_offers,
            },
            &bob,
        )
        .unwrap();
        assert_eq!(c3.transfers.len(), 2);
        assert!(c3.state.unwrap().completed);

        for t in &c3.transfers {
            if t.from_profile_id == "alice" {
                apply_swap_transfer(&def, &mut alice, &mut bob, &t.offer).unwrap();
            } else {
                apply_swap_transfer(&def, &mut bob, &mut alice, &t.offer).unwrap();
            }
        }
        assert_eq!(alice.gifts.get("sunberry").copied().unwrap_or(0), 0);
        assert_eq!(bob.gifts.get("sunberry").copied().unwrap_or(0), 1);
        assert_eq!(bob.traded_items.get("sunberry").copied().unwrap_or(0), 1);
        assert!(alice.curios.contains("postcard:meadow"));
    }

    #[test]
    fn coop_and_solo_rescue_relay_unlock_keepsake_and_relay_guardian_form() {
        let def = sample_def();
        let mut relay = apply_relay_command(
            None,
            "alice",
            "relay-1",
            &RelayCommand::StartCoop {
                partner_profile_id: "bob".into(),
            },
        )
        .unwrap()
        .unwrap();

        assert!(!record_relay_step(&mut relay, "alice").unwrap());
        assert_eq!(
            record_relay_step(&mut relay, "alice"),
            Err(LinkCableError::Conflict)
        );
        assert!(record_relay_step(&mut relay, "bob").unwrap());
        assert!(relay.completed);

        let mut alice = club::adopt(&def);
        let effect = award_relay_keepsake(&def, &mut alice, RelayMode::Coop).unwrap();
        assert!(alice.relay_badges.contains(RELAY_BADGE_ID));
        assert!(alice.curios.contains(RELAY_KEEPSAKE_ID));
        assert!(alice.unlocked_forms["pip"].contains(COOP_FORM_ID));
        assert!(matches!(effect, ClubEffect::Reward { .. }));

        // Companion can immediately equip the unlocked Relay Guardian form.
        forms::equip_form(&def, &mut alice, "pip", COOP_FORM_ID).unwrap();
        assert_eq!(
            alice.equipped_forms.get("pip").map(String::as_str),
            Some(COOP_FORM_ID)
        );

        // Solo fallback path also unlocks the keepsake & Relay Guardian form after 2 steps.
        let mut solo = apply_relay_command(None, "alice", "relay-2", &RelayCommand::StartSolo)
            .unwrap()
            .unwrap();
        assert!(!record_relay_step(&mut solo, "alice").unwrap());
        assert!(record_relay_step(&mut solo, "alice").unwrap());
        let mut solo_club = club::adopt(&def);
        award_relay_keepsake(&def, &mut solo_club, RelayMode::Solo).unwrap();
        assert!(solo_club.relay_badges.contains(SOLO_RELAY_BADGE_ID));
        assert!(solo_club.unlocked_forms["pip"].contains(COOP_FORM_ID));
    }
}
