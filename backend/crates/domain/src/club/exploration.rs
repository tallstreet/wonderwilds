//! Overworld shortcuts, hidden secrets, and curios.
use super::{ClubDefinition, ClubEffect, ClubError, ClubState};

pub fn shortcut_key(scene: &str, shortcut_id: &str) -> String {
    format!("{scene}:{shortcut_id}")
}

pub fn secret_key(scene: &str, secret_id: &str) -> String {
    format!("{scene}:{secret_id}")
}

pub fn unlock_shortcut(
    def: &ClubDefinition,
    state: &mut ClubState,
    scene: &str,
    shortcut_id: &str,
) -> Result<ClubEffect, ClubError> {
    if shortcut_id.is_empty() || state.scene != scene || !def.scenes.contains_key(scene) {
        return Err(ClubError::IllegalAction);
    }
    let key = shortcut_key(scene, shortcut_id);
    let inserted = state.unlocked_shortcuts.insert(key);
    Ok(ClubEffect::Notice {
        title: if inserted {
            "Shortcut opened!".into()
        } else {
            "Shortcut already open".into()
        },
        text: "A new trail connection is open for your Rescue Club.".into(),
    })
}

pub fn record_secret(
    def: &ClubDefinition,
    state: &mut ClubState,
    scene: &str,
    secret_id: &str,
) -> Result<ClubEffect, ClubError> {
    if secret_id.is_empty() || state.scene != scene || !def.scenes.contains_key(scene) {
        return Err(ClubError::IllegalAction);
    }
    let key = secret_key(scene, secret_id);
    let inserted = state.secrets_found.insert(key);
    Ok(ClubEffect::Notice {
        title: if inserted {
            "Secret discovered!".into()
        } else {
            "Secret already noted".into()
        },
        text: "You marked this hidden spot in your field notebook.".into(),
    })
}
