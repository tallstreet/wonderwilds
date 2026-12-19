//! Companion trick loadouts and field ability charges.
use super::collection_evolution;
use super::{ClubDefinition, ClubEffect, ClubError, ClubState};

pub const MAX_EQUIPPED_TRICKS: usize = collection_evolution::MAX_ACTIVE_FIELD_TRICKS;

pub fn equip_tricks(
    def: &ClubDefinition,
    state: &mut ClubState,
    friend_id: &str,
    tricks: &[String],
) -> Result<ClubEffect, ClubError> {
    let normalized = collection_evolution::validate_trick_loadout(def, state, friend_id, tricks)?;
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
