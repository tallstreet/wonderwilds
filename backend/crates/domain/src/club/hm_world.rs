//! Mechanic #5: Nonlinear world design, visible HM ability shortcuts,
//! secret alcoves, and mid-game open hub progression.
use super::exploration::shortcut_key;
use super::{
    ClubDefinition, ClubEffect, ClubError, ClubState, MissionDef, SceneDef, ShortcutDef,
    WORLD_HEIGHT, WORLD_WIDTH,
};
use std::collections::BTreeSet;

/// Evaluates whether a mission's prerequisites are satisfied, supporting both
/// `requires` (all must be complete) and `requiresAny` (at least one must be complete).
pub fn mission_available(state: &ClubState, mission: &MissionDef) -> bool {
    mission
        .requires
        .iter()
        .all(|required| state.completed.contains(required))
        && (mission.requires_any.is_empty()
            || mission
                .requires_any
                .iter()
                .any(|required| state.completed.contains(required)))
}

/// Returns the active or partner companion ID that satisfies `shortcut`'s
/// ability requirement, if one is currently with the player.
pub fn matching_companion<'a>(
    def: &ClubDefinition,
    state: &'a ClubState,
    shortcut: &ShortcutDef,
) -> Option<&'a str> {
    let mut candidates: Vec<&str> = Vec::with_capacity(2);
    if state.friends.contains_key(&state.active_friend) {
        candidates.push(state.active_friend.as_str());
    }
    if let Some(partner) = state.partner_friend.as_deref()
        && state.friends.contains_key(partner)
        && !candidates.contains(&partner)
    {
        candidates.push(partner);
    }

    if let Some(required_friend) = shortcut.required_friend.as_deref() {
        return candidates.into_iter().find(|id| *id == required_friend);
    }
    if let Some(required_type) = shortcut.required_type.as_deref() {
        return candidates.into_iter().find(|id| {
            def.companions
                .get(*id)
                .is_some_and(|c| c.companion_type == required_type)
        });
    }
    candidates.into_iter().next()
}

/// Returns true when the player has a matching companion (active or partner) for `shortcut`.
pub fn has_shortcut_companion(
    def: &ClubDefinition,
    state: &ClubState,
    shortcut: &ShortcutDef,
) -> bool {
    matching_companion(def, state, shortcut).is_some()
}

/// Returns the curiosity hint shown when inspecting a locked shortcut without
/// the required companion.
pub fn curiosity_hint(def: &ClubDefinition, shortcut: &ShortcutDef) -> String {
    if let Some(hint) = &shortcut.hint {
        return hint.clone();
    }
    if let Some(friend_id) = shortcut.required_friend.as_deref()
        && let Some(companion) = def.companions.get(friend_id)
    {
        return format!(
            "{} — a companion who knows {} could open the way!",
            shortcut.label, companion.ability
        );
    }
    format!(
        "{} — a Rescue Club companion could open this path!",
        shortcut.label
    )
}

/// Returns true when an unlocked shortcut in `scene` connects directly to `to`.
pub fn can_travel_via_shortcut(scene: &SceneDef, state: &ClubState, to: &str) -> bool {
    scene.shortcuts.iter().any(|shortcut| {
        shortcut.to.as_deref() == Some(to)
            && state
                .unlocked_shortcuts
                .contains(&shortcut_key(&scene.id, &shortcut.id))
    })
}

/// Authoritatively unlocks a visible HM shortcut or secret alcove, verifying the
/// required companion (active or partner) and granting its one-time discovery reward.
pub fn unlock_shortcut(
    def: &ClubDefinition,
    state: &mut ClubState,
    scene_id: &str,
    shortcut_id: &str,
) -> Result<ClubEffect, ClubError> {
    if shortcut_id.is_empty() || state.scene != scene_id {
        return Err(ClubError::IllegalAction);
    }
    let scene = def.scenes.get(scene_id).ok_or(ClubError::IllegalAction)?;
    let key = shortcut_key(scene_id, shortcut_id);

    let Some(shortcut) = scene.shortcuts.iter().find(|s| s.id == shortcut_id) else {
        // Preserve compatibility for ad-hoc shortcut IDs not authored on the scene.
        let inserted = state.unlocked_shortcuts.insert(key);
        return Ok(ClubEffect::Notice {
            title: if inserted {
                "Shortcut opened!".into()
            } else {
                "Shortcut already open".into()
            },
            text: "A new trail connection is open for your Rescue Club.".into(),
        });
    };

    if state.unlocked_shortcuts.contains(&key) {
        return Ok(ClubEffect::Notice {
            title: format!("{} is open", shortcut.label),
            text: shortcut
                .unlocked_text
                .clone()
                .unwrap_or_else(|| "This Rescue Club shortcut is already open.".into()),
        });
    }

    let helper_id = matching_companion(def, state, shortcut)
        .ok_or(ClubError::IllegalAction)?
        .to_string();
    let companion = def
        .companions
        .get(&helper_id)
        .ok_or_else(|| ClubError::InvalidContent(format!("missing companion {helper_id}")))?;

    state.unlocked_shortcuts.insert(key);

    if let Some(item_id) = &shortcut.reward_item {
        *state.gifts.entry(item_id.clone()).or_insert(0) += 1;
        super::discover(state, &shortcut.reward_item);
    }
    if let Some(curio_id) = &shortcut.curio {
        state.curios.insert(curio_id.clone());
    }

    let growth = super::grow(def, state, shortcut.reward_xp, &helper_id)?;
    let mut text = shortcut.unlocked_text.clone().unwrap_or_else(|| {
        format!(
            "{} used {} to open {}!",
            companion.name, companion.ability, shortcut.label
        )
    });
    if growth.level_up {
        text.push_str(&format!(
            " {} reached level {}!",
            companion.name, growth.level
        ));
    }

    Ok(ClubEffect::Reward {
        speaker: companion.name.clone(),
        title: format!("{} unlocked!", shortcut.label),
        text,
        portrait: Some(
            companion
                .art
                .clone()
                .unwrap_or_else(|| companion.id.clone()),
        ),
        item: None,
        patch: None,
        joined: None,
        gift: shortcut.reward_item.clone(),
        quest: None,
        finale: false,
        training: false,
        collected: None,
        growth,
    })
}

/// Validates authored HM shortcuts and `requiresAny` mission prerequisites.
pub fn validate_hm_world(def: &ClubDefinition) -> Result<(), ClubError> {
    let invalid = ClubError::InvalidContent;
    for (scene_id, scene) in &def.scenes {
        let mut seen_shortcuts = BTreeSet::new();
        for shortcut in &scene.shortcuts {
            if shortcut.id.is_empty() {
                return Err(invalid(format!("scene {scene_id} has empty shortcut id")));
            }
            if !seen_shortcuts.insert(shortcut.id.clone()) {
                return Err(invalid(format!(
                    "scene {scene_id} has duplicate shortcut {}",
                    shortcut.id
                )));
            }
            if let Some(friend) = &shortcut.required_friend
                && !def.companions.contains_key(friend)
            {
                return Err(invalid(format!(
                    "shortcut {scene_id}:{} requires missing companion {friend}",
                    shortcut.id
                )));
            }
            if let Some(item) = &shortcut.reward_item
                && !def.items.contains_key(item)
            {
                return Err(invalid(format!(
                    "shortcut {scene_id}:{} rewards missing item {item}",
                    shortcut.id
                )));
            }
            if let Some(to) = &shortcut.to
                && !def.scenes.contains_key(to)
            {
                return Err(invalid(format!(
                    "shortcut {scene_id}:{} points at missing scene {to}",
                    shortcut.id
                )));
            }
            if shortcut.x >= WORLD_WIDTH || shortcut.y >= WORLD_HEIGHT {
                return Err(invalid(format!(
                    "shortcut {scene_id}:{} position ({}, {}) is outside world bounds",
                    shortcut.id, shortcut.x, shortcut.y
                )));
            }
        }
    }
    for mission in &def.missions {
        for required in &mission.requires_any {
            if !def.missions.iter().any(|other| &other.id == required) {
                return Err(invalid(format!(
                    "mission {} requiresAny missing mission {required}",
                    mission.id
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{ClubCommand, adopt, apply, validate};

    fn bundled_def() -> ClubDefinition {
        let json = include_str!("../../../../../content/club/bundled.v1.json");
        let def: ClubDefinition = serde_json::from_str(json).expect("valid bundled club JSON");
        validate(&def).expect("bundled club content validates");
        def
    }

    #[test]
    fn all_six_early_hm_shortcuts_are_authored_and_valid() {
        let def = bundled_def();
        let expected = [
            ("village", "vine-chasm", "clover", "Vine weave", "sunberry"),
            (
                "orchard",
                "sandstone-wall",
                "pebble",
                "Quake tap",
                "amberfig",
            ),
            ("cove", "misty-stones", "moss", "Mist sense", "reedpearl"),
            (
                "meadow",
                "star-archway",
                "luma",
                "Starlight glow",
                "bellflower",
            ),
            ("glade", "wind-ledge", "breeze", "Gust glide", "cloudpetal"),
            (
                "village",
                "frost-bridge",
                "frost",
                "Crystal chill",
                "frostmint",
            ),
        ];
        for (scene_id, shortcut_id, friend_id, ability, reward_item) in expected {
            let scene = def
                .scenes
                .get(scene_id)
                .unwrap_or_else(|| panic!("missing scene {scene_id}"));
            let shortcut = scene
                .shortcuts
                .iter()
                .find(|s| s.id == shortcut_id)
                .unwrap_or_else(|| panic!("missing shortcut {scene_id}:{shortcut_id}"));
            assert_eq!(shortcut.required_friend.as_deref(), Some(friend_id));
            assert_eq!(shortcut.reward_item.as_deref(), Some(reward_item));
            assert!(shortcut.reward_xp > 0);
            let hint = curiosity_hint(&def, shortcut);
            assert!(
                hint.contains(ability),
                "hint for {scene_id}:{shortcut_id} should mention {ability}: {hint}"
            );
        }
        let wind_ledge = def.scenes["glade"]
            .shortcuts
            .iter()
            .find(|s| s.id == "wind-ledge")
            .expect("wind-ledge shortcut");
        assert_eq!(wind_ledge.to.as_deref(), Some("windmills"));
    }

    #[test]
    fn unlock_shortcut_requires_matching_active_or_partner_companion_and_rewards_once() {
        let def = bundled_def();
        let mut state = adopt(&def);
        assert_eq!(state.scene, "village");

        // Without Clover, UnlockShortcut is rejected authoritatively.
        let err = apply(
            &def,
            &state,
            &ClubCommand::UnlockShortcut {
                scene: "village".into(),
                shortcut_id: "vine-chasm".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err, ClubError::IllegalAction);
        assert!(!state.unlocked_shortcuts.contains("village:vine-chasm"));

        // Recruit Clover as partner (while Pip remains active).
        state.friends.insert("clover".into(), 0);
        state.partner_friend = Some("clover".into());

        let outcome = apply(
            &def,
            &state,
            &ClubCommand::UnlockShortcut {
                scene: "village".into(),
                shortcut_id: "vine-chasm".into(),
            },
        )
        .expect("partner companion unlocks shortcut");
        state = outcome.state;
        assert!(state.unlocked_shortcuts.contains("village:vine-chasm"));
        assert_eq!(state.gifts.get("sunberry").copied(), Some(1));
        assert!(state.curios.contains("sunberry-vine-cache"));
        assert_eq!(state.friends.get("clover").copied(), Some(12));
        assert!(matches!(
            outcome.effect,
            ClubEffect::Reward {
                gift: Some(ref item),
                ref growth,
                ..
            } if item == "sunberry" && growth.friend == "clover" && growth.xp == 12
        ));

        // Second unlock is idempotent and does not duplicate item or XP.
        let repeat = apply(
            &def,
            &state,
            &ClubCommand::UnlockShortcut {
                scene: "village".into(),
                shortcut_id: "vine-chasm".into(),
            },
        )
        .expect("repeat unlock returns notice");
        assert!(matches!(repeat.effect, ClubEffect::Notice { .. }));
        assert_eq!(repeat.state.gifts.get("sunberry").copied(), Some(1));
        assert_eq!(repeat.state.friends.get("clover").copied(), Some(12));
    }

    #[test]
    fn unlocked_wind_ledge_shortcut_enables_direct_travel_to_windmills() {
        let def = bundled_def();
        let mut state = adopt(&def);
        state.scene = "glade".into();
        state.friends.insert("breeze".into(), 0);
        state.active_friend = "breeze".into();

        // Direct travel from glade to windmills is illegal before unlocking wind-ledge.
        let blocked = apply(
            &def,
            &state,
            &ClubCommand::Travel {
                to: "windmills".into(),
                position: None,
            },
        )
        .unwrap_err();
        assert_eq!(blocked, ClubError::IllegalAction);

        // Unlock wind-ledge with active companion Breeze.
        state = apply(
            &def,
            &state,
            &ClubCommand::UnlockShortcut {
                scene: "glade".into(),
                shortcut_id: "wind-ledge".into(),
            },
        )
        .expect("unlock wind-ledge")
        .state;
        assert!(state.unlocked_shortcuts.contains("glade:wind-ledge"));

        // Direct travel to windmills now succeeds!
        let traveled = apply(
            &def,
            &state,
            &ClubCommand::Travel {
                to: "windmills".into(),
                position: None,
            },
        )
        .expect("travel via unlocked shortcut");
        assert_eq!(traveled.state.scene, "windmills");
        assert_eq!(traveled.state.arrival_from.as_deref(), Some("glade"));
    }

    #[test]
    fn mid_game_open_hub_unlocks_all_four_outer_regions_after_berries_plus_chimes_or_lantern() {
        let def = bundled_def();
        let outer_ids = [
            "vine-bridge",
            "canyon-cache",
            "windmill-vane",
            "tide-riddle",
        ];
        let outer_missions: Vec<&MissionDef> = outer_ids
            .iter()
            .map(|id| {
                def.missions
                    .iter()
                    .find(|m| m.id == *id)
                    .unwrap_or_else(|| panic!("missing mission {id}"))
            })
            .collect();

        // Fresh state: all 4 locked.
        let mut state = adopt(&def);
        for mission in &outer_missions {
            assert!(
                !mission_available(&state, mission),
                "{} should be locked",
                mission.id
            );
        }

        // Berries only: still locked until chimes OR lantern.
        state.completed.insert("berries".into());
        for mission in &outer_missions {
            assert!(
                !mission_available(&state, mission),
                "{} needs chimes or lantern",
                mission.id
            );
        }

        // Berries + chimes: all 4 outer regions open in any order!
        let mut via_chimes = state.clone();
        via_chimes.completed.insert("chimes".into());
        for mission in &outer_missions {
            assert!(
                mission_available(&via_chimes, mission),
                "{} should open after berries+chimes",
                mission.id
            );
        }

        // Berries + lantern: all 4 outer regions open in any order!
        let mut via_lantern = state.clone();
        via_lantern.completed.insert("lantern".into());
        for mission in &outer_missions {
            assert!(
                mission_available(&via_lantern, mission),
                "{} should open after berries+lantern",
                mission.id
            );
        }
    }

    #[test]
    fn validate_hm_world_rejects_broken_shortcuts_and_requires_any() {
        let mut def = bundled_def();
        def.scenes
            .get_mut("village")
            .unwrap()
            .shortcuts
            .push(ShortcutDef {
                id: "bad-friend".into(),
                label: "Bad".into(),
                required_friend: Some("ghost".into()),
                required_type: None,
                to: None,
                hint: None,
                unlocked_text: None,
                reward_item: None,
                reward_xp: 0,
                curio: None,
                obstacle_kind: None,
                x: 50,
                y: 50,
            });
        assert!(matches!(validate(&def), Err(ClubError::InvalidContent(_))));

        let mut def2 = bundled_def();
        def2.missions[0]
            .requires_any
            .push("nonexistent-mission".into());
        assert!(matches!(validate(&def2), Err(ClubError::InvalidContent(_))));
    }
}
