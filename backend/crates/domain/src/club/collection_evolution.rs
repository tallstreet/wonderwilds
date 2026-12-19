//! Collection loop (3-starter recruitment), visible stage/keepsake forms, and
//! 2-of-4 field trick loadouts with deterministic gameplay perks.
use super::{ClubDefinition, ClubError, ClubState, profile_level};

/// Maximum number of active field tricks a companion can equip at once (pick 2 of 4).
pub const MAX_ACTIVE_FIELD_TRICKS: usize = 2;

pub const FORM_DEFAULT: &str = "default";
pub const FORM_ROOKIE: &str = "rookie";
pub const FORM_SCOUT: &str = "scout";
pub const FORM_GUARDIAN: &str = "guardian";
pub const FORM_KEEPSAKE: &str = "keepsake";

pub const TRICK_SNIFF_TREATS: &str = "sniff_treats";
pub const TRICK_TRAIL_SPRINT: &str = "trail_sprint";
pub const TRICK_CALM_CRITTERS: &str = "calm_critters";
pub const TRICK_DOUBLE_HARVEST: &str = "double_harvest";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldTrickSpec {
    pub id: &'static str,
    pub unlock_level: u32,
}

pub const CORE_FIELD_TRICKS: [FieldTrickSpec; 4] = [
    FieldTrickSpec {
        id: TRICK_SNIFF_TREATS,
        unlock_level: 1,
    },
    FieldTrickSpec {
        id: TRICK_TRAIL_SPRINT,
        unlock_level: 2,
    },
    FieldTrickSpec {
        id: TRICK_CALM_CRITTERS,
        unlock_level: 3,
    },
    FieldTrickSpec {
        id: TRICK_DOUBLE_HARVEST,
        unlock_level: 5,
    },
];

pub fn companion_level(def: &ClubDefinition, state: &ClubState, friend_id: &str) -> u32 {
    let total_xp = state.friends.get(friend_id).copied().unwrap_or(0);
    profile_level(def, total_xp).0
}

fn ability_slug(ability: &str) -> String {
    let mut slug = String::with_capacity(ability.len());
    let mut prev_underscore = false;
    for ch in ability.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !slug.is_empty() {
            slug.push('_');
            prev_underscore = true;
        }
    }
    slug.trim_end_matches('_').to_owned()
}

/// Return the unlock level for a trick if it is valid for this companion.
pub fn trick_unlock_level(def: &ClubDefinition, friend_id: &str, trick_id: &str) -> Option<u32> {
    if let Some(trick) = def.tricks.get(trick_id) {
        return Some(trick.unlock_level);
    }
    if let Some(spec) = CORE_FIELD_TRICKS.iter().find(|spec| spec.id == trick_id) {
        return Some(spec.unlock_level);
    }
    if def.tricks.is_empty()
        && let Some(companion) = def.companions.get(friend_id)
        && ability_slug(&companion.ability) == trick_id
    {
        return Some(1);
    }
    None
}

/// Validate a companion's equipped field tricks (up to 2 unique, unlocked tricks).
pub fn validate_trick_loadout(
    def: &ClubDefinition,
    state: &ClubState,
    friend_id: &str,
    tricks: &[String],
) -> Result<Vec<String>, ClubError> {
    if !state.friends.contains_key(friend_id) || tricks.len() > MAX_ACTIVE_FIELD_TRICKS {
        return Err(ClubError::IllegalAction);
    }
    let level = companion_level(def, state, friend_id);
    let mut normalized = Vec::with_capacity(tricks.len());
    for trick in tricks {
        if trick.is_empty() || normalized.iter().any(|existing| existing == trick) {
            return Err(ClubError::IllegalAction);
        }
        let Some(unlock_level) = trick_unlock_level(def, friend_id, trick) else {
            return Err(ClubError::IllegalAction);
        };
        if level < unlock_level {
            return Err(ClubError::IllegalAction);
        }
        normalized.push(trick.clone());
    }
    Ok(normalized)
}

pub fn has_equipped_trick(state: &ClubState, friend_id: &str, trick_id: &str) -> bool {
    state
        .equipped_tricks
        .get(friend_id)
        .is_some_and(|tricks| tricks.iter().any(|id| id == trick_id))
}

/// Bonus pickup XP conferred by the active friend's `sniff_treats` trick.
pub fn pickup_xp_bonus(state: &ClubState) -> u32 {
    u32::from(has_equipped_trick(
        state,
        &state.active_friend,
        TRICK_SNIFF_TREATS,
    ))
}

/// Item yield on non-reserved harvest nodes conferred by `double_harvest`.
pub fn harvest_yield(state: &ClubState) -> u32 {
    if has_equipped_trick(state, &state.active_friend, TRICK_DOUBLE_HARVEST) {
        2
    } else {
        1
    }
}

/// Bonus training XP conferred by `trail_sprint`.
pub fn practice_xp_bonus(state: &ClubState) -> u32 {
    if has_equipped_trick(state, &state.active_friend, TRICK_TRAIL_SPRINT) {
        2
    } else {
        0
    }
}

/// Bonus friendship XP when feeding a companion with `calm_critters` equipped.
pub fn feed_xp_bonus(state: &ClubState, friend_id: &str) -> u32 {
    if has_equipped_trick(state, friend_id, TRICK_CALM_CRITTERS) {
        2
    } else {
        0
    }
}

pub fn stage_form_for_level(level: u32) -> &'static str {
    if level >= 5 {
        FORM_GUARDIAN
    } else if level >= 2 {
        FORM_SCOUT
    } else {
        FORM_ROOKIE
    }
}

pub fn has_home_region_patch(def: &ClubDefinition, state: &ClubState, friend_id: &str) -> bool {
    let Some(companion) = def.companions.get(friend_id) else {
        return false;
    };
    def.missions.iter().any(|mission| {
        mission.area == companion.home
            && mission.reward.patch.is_some()
            && state.completed.contains(&mission.id)
    })
}

fn keepsake_unlocked(def: &ClubDefinition, state: &ClubState, friend_id: &str, level: u32) -> bool {
    if has_home_region_patch(def, state, friend_id) {
        return true;
    }
    let earned_patches = def
        .missions
        .iter()
        .filter(|mission| mission.reward.patch.is_some() && state.completed.contains(&mission.id))
        .count();
    level >= 5 && earned_patches >= 3
}

/// Ensure all level- and patch-earned forms for a joined companion are recorded in state.
/// When `auto_equip_stage` is true (e.g., on stage-up), upgrades default/prior stage forms
/// to the newly reached stage form while preserving custom forms like `keepsake`.
pub fn sync_unlocked_forms_for_friend(
    def: &ClubDefinition,
    state: &mut ClubState,
    friend_id: &str,
    auto_equip_stage: bool,
) {
    if !state.friends.contains_key(friend_id) {
        return;
    }
    let level = companion_level(def, state, friend_id);
    let earned_keepsake = keepsake_unlocked(def, state, friend_id, level);
    let unlocked = state
        .unlocked_forms
        .entry(friend_id.to_owned())
        .or_default();
    unlocked.insert(FORM_ROOKIE.to_owned());
    if level >= 2 {
        unlocked.insert(FORM_SCOUT.to_owned());
    }
    if level >= 5 {
        unlocked.insert(FORM_GUARDIAN.to_owned());
    }
    if earned_keepsake {
        unlocked.insert(FORM_KEEPSAKE.to_owned());
    }
    for form in def.forms.values() {
        if form.companion_id == friend_id
            && level >= form.min_level
            && form
                .badge_required
                .as_ref()
                .is_none_or(|badge| state.relay_badges.contains(badge))
        {
            unlocked.insert(form.id.clone());
        }
    }
    if auto_equip_stage {
        let current = state.equipped_forms.get(friend_id).map(String::as_str);
        if matches!(
            current,
            None | Some(FORM_DEFAULT) | Some(FORM_ROOKIE) | Some(FORM_SCOUT)
        ) {
            state
                .equipped_forms
                .insert(friend_id.to_owned(), stage_form_for_level(level).to_owned());
        }
    }
}

pub fn sync_all_unlocked_forms(def: &ClubDefinition, state: &mut ClubState) {
    let joined: Vec<String> = state.friends.keys().cloned().collect();
    for friend_id in joined {
        sync_unlocked_forms_for_friend(def, state, &friend_id, false);
    }
}

pub fn is_form_unlocked(
    def: &ClubDefinition,
    state: &ClubState,
    friend_id: &str,
    form: &str,
) -> bool {
    if !state.friends.contains_key(friend_id) {
        return false;
    }
    if form == FORM_DEFAULT || form == FORM_ROOKIE {
        return true;
    }
    if state
        .unlocked_forms
        .get(friend_id)
        .is_some_and(|forms| forms.contains(form))
    {
        return true;
    }
    let level = companion_level(def, state, friend_id);
    match form {
        FORM_SCOUT => level >= 2,
        FORM_GUARDIAN => level >= 5,
        FORM_KEEPSAKE => keepsake_unlocked(def, state, friend_id, level),
        _ => false,
    }
}

/// If the player adopted a non-default starter (Mochi or Skipper), completing the
/// village berry errand recruits the default starter (Pip) so all 10 companions
/// remain recruitable solo.
pub fn maybe_recruit_default_starter(
    def: &ClubDefinition,
    state: &mut ClubState,
    mission_id: &str,
    current_recruit: Option<String>,
) -> Option<String> {
    if current_recruit.is_some() {
        return current_recruit;
    }
    if mission_id == "berries" && !state.friends.contains_key(&def.starter_friend) {
        state.friends.insert(def.starter_friend.clone(), 0);
        sync_unlocked_forms_for_friend(def, state, &def.starter_friend, false);
        return Some(def.starter_friend.clone());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{
        ClubCommand, ClubEffect, adopt_with_starter, apply, finish_mission, finish_practice,
    };

    fn definition() -> ClubDefinition {
        serde_json::from_str(include_str!("../../../../../content/club/bundled.v1.json"))
            .expect("bundled club")
    }

    #[test]
    fn non_pip_starter_can_recruit_pip_from_berries_mission() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("skipper")).expect("adopt skipper");
        assert!(!state.friends.contains_key("pip"));
        assert!(state.friends.contains_key("skipper"));

        let effect = finish_mission(&def, &mut state, "berries").expect("finish berries");
        assert!(state.friends.contains_key("pip"));
        match effect {
            ClubEffect::Reward { joined, .. } => assert_eq!(joined.as_deref(), Some("pip")),
            other => panic!("expected reward, got {other:?}"),
        }
    }

    #[test]
    fn starter_mission_acknowledges_existing_bond_instead_of_rejoining() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("mochi")).expect("adopt mochi");
        assert!(state.friends.contains_key("mochi"));

        let effect = finish_mission(&def, &mut state, "chimes").expect("finish chimes");
        match effect {
            ClubEffect::Reward {
                joined,
                title,
                text,
                ..
            } => {
                assert_eq!(joined, None);
                assert!(title.contains("Bond with Mochi strengthened"), "{title}");
                assert!(text.contains("already travelling with you"), "{text}");
                assert!(!text.contains("joins the rescue club"), "{text}");
            }
            other => panic!("expected reward, got {other:?}"),
        }
    }

    #[test]
    fn tricks_enforce_two_slot_limit_and_unlock_levels() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");

        // Level 1 can equip sniff_treats, but not trail_sprint (Lv. 2).
        state = apply(
            &def,
            &state,
            &ClubCommand::EquipTricks {
                friend_id: "pip".into(),
                tricks: vec![TRICK_SNIFF_TREATS.into()],
            },
        )
        .expect("equip lv1 trick")
        .state;
        assert!(has_equipped_trick(&state, "pip", TRICK_SNIFF_TREATS));

        assert!(
            apply(
                &def,
                &state,
                &ClubCommand::EquipTricks {
                    friend_id: "pip".into(),
                    tricks: vec![TRICK_TRAIL_SPRINT.into()],
                },
            )
            .is_err()
        );

        // Raise Pip to Lv. 5 (128+ XP): can pick any 2 of 4, but 3 is rejected.
        state.friends.insert("pip".into(), 140);
        state = apply(
            &def,
            &state,
            &ClubCommand::EquipTricks {
                friend_id: "pip".into(),
                tricks: vec![TRICK_TRAIL_SPRINT.into(), TRICK_DOUBLE_HARVEST.into()],
            },
        )
        .expect("equip 2 tricks")
        .state;
        assert_eq!(
            state.equipped_tricks.get("pip"),
            Some(&vec![
                TRICK_TRAIL_SPRINT.to_owned(),
                TRICK_DOUBLE_HARVEST.to_owned()
            ])
        );

        assert!(
            apply(
                &def,
                &state,
                &ClubCommand::EquipTricks {
                    friend_id: "pip".into(),
                    tricks: vec![
                        TRICK_SNIFF_TREATS.into(),
                        TRICK_TRAIL_SPRINT.into(),
                        TRICK_CALM_CRITTERS.into(),
                    ],
                },
            )
            .is_err()
        );
    }

    #[test]
    fn equipped_tricks_confer_real_domain_perks() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        // Complete berries first so village berry nodes are non-reserved.
        finish_mission(&def, &mut state, "berries").expect("finish berries");
        state.harvested.clear();
        state.friends.insert("pip".into(), 140); // Lv. 5

        // Equip sniff_treats + double_harvest and collect a village sunberry.
        state = apply(
            &def,
            &state,
            &ClubCommand::EquipTricks {
                friend_id: "pip".into(),
                tricks: vec![TRICK_SNIFF_TREATS.into(), TRICK_DOUBLE_HARVEST.into()],
            },
        )
        .expect("equip harvest tricks")
        .state;
        let gifts_before = state.gifts.get("sunberry").copied().unwrap_or(0);
        let out = apply(
            &def,
            &state,
            &ClubCommand::Interact {
                entity_id: "berry1".into(),
                position: None,
            },
        )
        .expect("collect with tricks");
        assert_eq!(
            out.state.gifts.get("sunberry").copied().unwrap_or(0),
            gifts_before + 2
        );
        let expected_pickup_xp =
            crate::club::affinity::boosted_xp_for_scene(&def, &state, &state.scene, def.pickup_xp)
                .0
                + 1
                + crate::club::affinity::FIELD_ABILITY_BONUS_XP;
        match out.effect {
            ClubEffect::Reward { growth, .. } => assert_eq!(growth.xp, expected_pickup_xp),
            other => panic!("expected reward, got {other:?}"),
        }

        // Equip trail_sprint + calm_critters and verify practice + feed bonuses.
        let mut state = apply(
            &def,
            &out.state,
            &ClubCommand::EquipTricks {
                friend_id: "pip".into(),
                tricks: vec![TRICK_TRAIL_SPRINT.into(), TRICK_CALM_CRITTERS.into()],
            },
        )
        .expect("equip training + feed tricks")
        .state;
        let expected_practice_xp = crate::club::affinity::boosted_xp_for_scene(
            &def,
            &state,
            &state.scene,
            def.training.xp,
        )
        .0 + 2;
        let practice = finish_practice(&def, &mut state).expect("practice");
        match practice {
            ClubEffect::Reward { growth, .. } => assert_eq!(growth.xp, expected_practice_xp),
            other => panic!("expected reward, got {other:?}"),
        }
        let feed_out = apply(
            &def,
            &state,
            &ClubCommand::Feed {
                item_id: "sunberry".into(),
                friend_id: Some("pip".into()),
            },
        )
        .expect("feed with calm_critters");
        let favorite_xp = def.gift_xp + def.gift_xp / 2;
        match feed_out.effect {
            ClubEffect::Reward { growth, .. } => assert_eq!(growth.xp, favorite_xp + 2),
            other => panic!("expected reward, got {other:?}"),
        }
    }

    #[test]
    fn stage_up_and_home_patch_unlock_forms_and_allow_equipping() {
        let def = definition();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        // Rookie is unlocked at Lv. 1, Scout is locked.
        assert!(is_form_unlocked(&def, &state, "pip", FORM_ROOKIE));
        assert!(!is_form_unlocked(&def, &state, "pip", FORM_SCOUT));

        // Feed/practice to Lv. 2 (20 XP) -> Scout unlocks and auto-equips.
        state.friends.insert("pip".into(), 12);
        let _ = finish_practice(&def, &mut state).expect("practice to lv2");
        assert!(
            state
                .unlocked_forms
                .get("pip")
                .is_some_and(|forms| forms.contains(FORM_SCOUT))
        );
        assert_eq!(
            state.equipped_forms.get("pip").map(String::as_str),
            Some(FORM_SCOUT)
        );

        // Complete village patch mission -> Keepsake unlocks and can be equipped.
        let _ = finish_mission(&def, &mut state, "berries").expect("berries patch");
        assert!(
            state
                .unlocked_forms
                .get("pip")
                .is_some_and(|forms| forms.contains(FORM_KEEPSAKE))
        );
        let equipped = apply(
            &def,
            &state,
            &ClubCommand::EquipForm {
                friend_id: "pip".into(),
                form: FORM_KEEPSAKE.into(),
            },
        )
        .expect("equip keepsake");
        assert_eq!(
            equipped.state.equipped_forms.get("pip").map(String::as_str),
            Some(FORM_KEEPSAKE)
        );
    }
}
