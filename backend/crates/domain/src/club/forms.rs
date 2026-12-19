//! Companion stage forms and unlockable outfits.
use super::{ClubDefinition, ClubEffect, ClubError, ClubState};

pub fn equip_form(
    def: &ClubDefinition,
    state: &mut ClubState,
    friend_id: &str,
    form: &str,
) -> Result<ClubEffect, ClubError> {
    if !state.friends.contains_key(friend_id) || form.is_empty() {
        return Err(ClubError::IllegalAction);
    }
    let unlocked = form == "default"
        || state
            .unlocked_forms
            .get(friend_id)
            .is_some_and(|forms| forms.contains(form));
    if !unlocked {
        return Err(ClubError::IllegalAction);
    }
    let friend = def
        .companions
        .get(friend_id)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing friend {friend_id}")))?;
    state
        .equipped_forms
        .insert(friend_id.to_owned(), form.to_owned());
    Ok(ClubEffect::Notice {
        title: format!("{} changed form", friend.name),
        text: format!("{} is now wearing the {form} form.", friend.name),
    })
}
