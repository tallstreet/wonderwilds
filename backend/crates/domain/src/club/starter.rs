//! Starter selection, dual-companion partner selection, and camp rest.
use std::collections::{BTreeMap, BTreeSet};

use super::{ClubDefinition, ClubEffect, ClubError, ClubState, MAX_ABILITY_CHARGES, RULES_VERSION};

pub const DEFAULT_STARTERS: [&str; 3] = ["pip", "mochi", "skipper"];

pub fn allowed_starters(def: &ClubDefinition) -> Vec<String> {
    if !def.starter_choices.is_empty() {
        return def.starter_choices.clone();
    }
    DEFAULT_STARTERS
        .iter()
        .filter(|id| def.companions.contains_key(**id))
        .map(|id| (*id).to_owned())
        .collect()
}

pub fn max_ability_charges(def: &ClubDefinition) -> u32 {
    def.max_ability_charges.clamp(1, MAX_ABILITY_CHARGES)
}

pub fn adopt_with_starter(
    def: &ClubDefinition,
    starter_friend: Option<&str>,
) -> Result<ClubState, ClubError> {
    let starter = match starter_friend {
        Some(choice) => {
            if !allowed_starters(def)
                .iter()
                .any(|allowed| allowed == choice)
            {
                return Err(ClubError::IllegalAction);
            }
            choice.to_owned()
        }
        None => def.starter_friend.clone(),
    };
    if !def.companions.contains_key(&starter) {
        return Err(ClubError::InvalidContent(format!(
            "missing starter friend {starter}"
        )));
    }
    let mut state = ClubState {
        content_version: def.version.clone(),
        rules_version: RULES_VERSION.into(),
        scene: def.start_scene.clone(),
        position: None,
        arrival_from: None,
        active_friend: starter.clone(),
        friends: BTreeMap::from([(starter.clone(), 0)]),
        gifts: def.items.keys().map(|id| (id.clone(), 0)).collect(),
        harvested: BTreeMap::new(),
        discovered: BTreeSet::new(),
        started: BTreeSet::new(),
        completed: BTreeSet::new(),
        clues: BTreeSet::new(),
        training_sessions: 0,
        tracked: None,
        partner_friend: None,
        ability_charges: max_ability_charges(def),
        equipped_tricks: BTreeMap::new(),
        unlocked_forms: BTreeMap::new(),
        equipped_forms: BTreeMap::new(),
        active_encounter: None,
        active_sound_swap: None,
        unlocked_shortcuts: BTreeSet::new(),
        secrets_found: BTreeSet::new(),
        curios: BTreeSet::new(),
        traded_items: BTreeMap::new(),
        relay_badges: BTreeSet::new(),
    };
    super::collection_evolution::sync_unlocked_forms_for_friend(def, &mut state, &starter, false);
    Ok(state)
}

pub fn select_partner(
    def: &ClubDefinition,
    state: &mut ClubState,
    friend_id: Option<&str>,
) -> Result<ClubEffect, ClubError> {
    match friend_id {
        None => {
            state.partner_friend = None;
            Ok(ClubEffect::Notice {
                title: "Partner rested".into(),
                text: "Your active friend will walk with you solo for now.".into(),
            })
        }
        Some(id) => {
            if !state.friends.contains_key(id) || state.active_friend == id {
                return Err(ClubError::IllegalAction);
            }
            let friend = def
                .companions
                .get(id)
                .ok_or_else(|| ClubError::InvalidContent(format!("missing friend {id}")))?;
            state.partner_friend = Some(id.to_owned());
            Ok(ClubEffect::Notice {
                title: format!("{} joined your team", friend.name),
                text: format!("{} is now paired as your trail partner.", friend.name),
            })
        }
    }
}

pub fn rest_at_camp(def: &ClubDefinition, state: &mut ClubState) -> Result<ClubEffect, ClubError> {
    let cap = max_ability_charges(def);
    state.ability_charges = cap;
    Ok(ClubEffect::Notice {
        title: "Rested at camp".into(),
        text: format!("Your companions feel refreshed ({cap}/{cap} ability charges)."),
    })
}
