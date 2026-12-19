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
    super::hm_world::unlock_shortcut(def, state, scene, shortcut_id)
}

pub fn record_secret(
    def: &ClubDefinition,
    state: &mut ClubState,
    scene: &str,
    secret_id: &str,
) -> Result<ClubEffect, ClubError> {
    super::secrets::record_secret(def, state, scene, secret_id)
}
