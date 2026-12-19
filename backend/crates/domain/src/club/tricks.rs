//! Companion trick loadouts and field ability charges.
use std::collections::BTreeSet;

use super::{ClubDefinition, ClubEffect, ClubError, ClubState};

pub const MAX_EQUIPPED_TRICKS: usize = 4;

pub fn equip_tricks(
    def: &ClubDefinition,
    state: &mut ClubState,
    friend_id: &str,
    tricks: &[String],
) -> Result<ClubEffect, ClubError> {
    if !state.friends.contains_key(friend_id) {
        return Err(ClubError::IllegalAction);
    }
    if tricks.len() > MAX_EQUIPPED_TRICKS {
        return Err(ClubError::IllegalAction);
    }
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::with_capacity(tricks.len());
    for trick in tricks {
        if trick.is_empty() || !seen.insert(trick.as_str()) {
            return Err(ClubError::IllegalAction);
        }
        if !def.tricks.is_empty() && !def.tricks.contains_key(trick) {
            return Err(ClubError::IllegalAction);
        }
        normalized.push(trick.clone());
    }
    let friend = def
        .companions
        .get(friend_id)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing friend {friend_id}")))?;
    state
        .equipped_tricks
        .insert(friend_id.to_owned(), normalized);
    Ok(ClubEffect::Notice {
        title: format!("{}'s tricks updated", friend.name),
        text: format!("{} is ready with their equipped tricks.", friend.name),
    })
}
