//! Unlisted world secrets, playground rumors, curios, and Mythic Companion #11 (Glimmer).
//!
//! None of these secrets appear in the Quest Journal. They are discovered through
//! subtle NPC/sign whispers and environmental curiosity, then authoritatively
//! validated and recorded here via `ClubCommand::RecordSecret`.
use super::{ClubDefinition, ClubEffect, ClubError, ClubState, done, exploration::secret_key};

pub const MYTHIC_COMPANION_ID: &str = "glimmer";
pub const GLIMMER_REQUIRED_FRIEND: &str = "luma";
pub const GLIMMER_REQUIRED_PATCHES: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnlistedSecret {
    pub scene: &'static str,
    pub id: &'static str,
    pub curio_id: &'static str,
    pub curio_name: &'static str,
    pub title: &'static str,
    pub discovered_text: &'static str,
    pub repeat_text: &'static str,
}

pub const UNLISTED_SECRETS: [UnlistedSecret; 5] = [
    UnlistedSecret {
        scene: "meadow",
        id: "reverse_chimes",
        curio_id: "melody_curio",
        curio_name: "Melody Curio",
        title: "Reverse Chimes!",
        discovered_text: "Ringing the three meadow flower chimes in reverse awoke a secret shimmer and a Melody Curio!",
        repeat_text: "The meadow chimes still hum softly with your Melody Curio.",
    },
    UnlistedSecret {
        scene: "cove",
        id: "golden_firefly",
        curio_id: "firefly_lantern",
        curio_name: "Firefly Lantern",
        title: "Golden Firefly!",
        discovered_text: "Under the harbor pier, a golden firefly drifted into a hidden Firefly Lantern keepsake!",
        repeat_text: "Your Firefly Lantern keepsake glows softly in your notebook.",
    },
    UnlistedSecret {
        scene: "village",
        id: "wishing_stump",
        curio_id: "sprout_sprite",
        curio_name: "Sprout Sprite",
        title: "Whispering Wishing Stump!",
        discovered_text: "Inspecting the old mossy stump three times woke a hidden Sprout Sprite gift!",
        repeat_text: "The mossy stump rustles happily where the Sprout Sprite waved hello.",
    },
    UnlistedSecret {
        scene: "orchard",
        id: "echo_stone",
        curio_id: "orchard_crest",
        curio_name: "Orchard Crest",
        title: "Echo Stone!",
        discovered_text: "Tapping the Echo Stone with your friend played a secret harmonic tune and revealed an Orchard Crest stamp!",
        repeat_text: "The Echo Stone hums back with your Orchard Crest stamp.",
    },
    UnlistedSecret {
        scene: "glade",
        id: "mythic_glimmer",
        curio_id: "prism_starlight",
        curio_name: "Prism Starlight",
        title: "Mythic Friend #11 — Glimmer!",
        discovered_text: "Following the hidden starlight trail with Luma revealed Glimmer, the mythic Star kitten with Prism shimmer! Glimmer joined your Field Guide as #11.",
        repeat_text: "Glimmer's starlight trail still shimmers softly through Whispering Glade.",
    },
];

pub fn find_unlisted_secret(scene: &str, secret_id: &str) -> Option<UnlistedSecret> {
    UNLISTED_SECRETS
        .iter()
        .copied()
        .find(|secret| secret.scene == scene && secret.id == secret_id)
}

pub fn patches_earned(def: &ClubDefinition, state: &ClubState) -> u32 {
    def.missions
        .iter()
        .filter(|mission| mission.reward.patch.is_some() && done(state, &mission.id))
        .count() as u32
}

pub fn is_secret_companion(friend_id: &str) -> bool {
    friend_id == MYTHIC_COMPANION_ID
}

pub fn is_companion_visible(friend_id: &str, state: &ClubState) -> bool {
    !is_secret_companion(friend_id)
        || state.friends.contains_key(friend_id)
        || state
            .secrets_found
            .contains(&secret_key("glade", "mythic_glimmer"))
}

pub fn can_discover_glimmer(def: &ClubDefinition, state: &ClubState) -> bool {
    state.scene == "glade"
        && state.active_friend == GLIMMER_REQUIRED_FRIEND
        && patches_earned(def, state) >= GLIMMER_REQUIRED_PATCHES
}

/// Optional playground-style whisper appended to a few existing NPCs and signs
/// until the player uncovers that secret.
pub fn rumor_for_entity(scene: &str, entity_id: &str, state: &ClubState) -> Option<&'static str> {
    let (secret_scene, secret_id, whisper) = match (scene, entity_id) {
        ("village", "sign-village") => (
            "village",
            "wishing_stump",
            "Scouts whisper that knocking on the old mossy stump three times wakes a tiny surprise.",
        ),
        ("meadow", "mochi") => (
            "meadow",
            "reverse_chimes",
            "Pssst... try ringing the three flower chimes backwards sometime and listen for a shimmer!",
        ),
        ("cove", "skipper") => (
            "cove",
            "golden_firefly",
            "Keep an eye under the harbor pier too — folks say a golden firefly hides in the shade there.",
        ),
        ("orchard", "sign-orchard") => (
            "orchard",
            "echo_stone",
            "Word around the orchard is that tapping the old Echo Stone with any friend plays a secret chord.",
        ),
        ("glade", "sign-glade") => (
            "glade",
            "mythic_glimmer",
            "Rumor says Luma can spot a hidden starlight trail here once your club has earned five rescue patches.",
        ),
        _ => return None,
    };
    if state
        .secrets_found
        .contains(&secret_key(secret_scene, secret_id))
    {
        None
    } else {
        Some(whisper)
    }
}

pub fn append_rumor(text: String, scene: &str, entity_id: &str, state: &ClubState) -> String {
    match rumor_for_entity(scene, entity_id, state) {
        Some(whisper) if !text.contains(whisper) => format!("{text} {whisper}"),
        _ => text,
    }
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

    if let Some(secret) = find_unlisted_secret(scene, secret_id) {
        if secret.id == "mythic_glimmer" && !can_discover_glimmer(def, state) {
            return Err(ClubError::IllegalAction);
        }
        let key = secret_key(scene, secret_id);
        let inserted = state.secrets_found.insert(key);
        state.curios.insert(secret.curio_id.into());
        if secret.id == "mythic_glimmer" && def.companions.contains_key(MYTHIC_COMPANION_ID) {
            state.friends.entry(MYTHIC_COMPANION_ID.into()).or_insert(0);
        }
        return Ok(ClubEffect::Notice {
            title: if inserted {
                secret.title.into()
            } else {
                format!("{} (already noted)", secret.title)
            },
            text: if inserted {
                secret.discovered_text.into()
            } else {
                secret.repeat_text.into()
            },
        });
    }

    if let Some(authored) = def
        .scenes
        .get(scene)
        .and_then(|s| s.secrets.iter().find(|item| item.id == secret_id))
    {
        if let Some(required_friend) = &authored.required_friend
            && state.active_friend != *required_friend
        {
            return Err(ClubError::IllegalAction);
        }
        let key = secret_key(scene, secret_id);
        let inserted = state.secrets_found.insert(key);
        if let Some(curio) = &authored.curio {
            state.curios.insert(curio.clone());
        }
        return Ok(ClubEffect::Notice {
            title: if inserted {
                format!("{}!", authored.label)
            } else {
                "Secret already noted".into()
            },
            text: "You marked this hidden spot in your field notebook.".into(),
        });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{ClubCommand, adopt, apply, snapshot};

    fn load_bundled() -> ClubDefinition {
        serde_json::from_str(include_str!("../../../../../content/club/bundled.v1.json"))
            .expect("bundled club definition")
    }

    fn earn_patches(def: &ClubDefinition, state: &mut ClubState, count: usize) {
        for mission in def
            .missions
            .iter()
            .filter(|m| m.reward.patch.is_some())
            .take(count)
        {
            state.completed.insert(mission.id.clone());
        }
    }

    #[test]
    fn unlisted_secrets_grant_expected_curios_and_stay_out_of_journal() {
        let def = load_bundled();
        let cases = [
            ("meadow", "reverse_chimes", "melody_curio"),
            ("cove", "golden_firefly", "firefly_lantern"),
            ("village", "wishing_stump", "sprout_sprite"),
            ("orchard", "echo_stone", "orchard_crest"),
        ];
        let mut state = adopt(&def);
        for (scene, secret_id, curio) in cases {
            state.scene = scene.into();
            let outcome = apply(
                &def,
                &state,
                &ClubCommand::RecordSecret {
                    scene: scene.into(),
                    secret_id: secret_id.into(),
                },
            )
            .expect("record unlisted secret");
            state = outcome.state;
            assert!(state.secrets_found.contains(&secret_key(scene, secret_id)));
            assert!(state.curios.contains(curio));
            let projected = snapshot(&def, &state).expect("project");
            assert!(
                projected
                    .journal
                    .iter()
                    .all(|entry| entry.id != secret_id && !entry.title.contains(secret_id)),
                "unlisted secret must not appear in journal"
            );
        }
    }

    #[test]
    fn glimmer_is_hidden_until_discovered_and_requires_glade_luma_and_five_patches() {
        let def = load_bundled();
        let mut state = adopt(&def);
        let initial_projection = snapshot(&def, &state).expect("initial project");
        assert!(
            initial_projection
                .friends
                .iter()
                .all(|f| f.id != MYTHIC_COMPANION_ID),
            "Glimmer must be hidden before discovery"
        );
        let base_friend_count = initial_projection.friends.len();

        // Wrong friend + too few patches in glade -> rejected
        state.scene = "glade".into();
        let err = apply(
            &def,
            &state,
            &ClubCommand::RecordSecret {
                scene: "glade".into(),
                secret_id: "mythic_glimmer".into(),
            },
        )
        .expect_err("requires luma and 5 patches");
        assert_eq!(err, ClubError::IllegalAction);

        // Luma active but only 4 patches -> rejected
        state.friends.insert("luma".into(), 0);
        state.active_friend = "luma".into();
        earn_patches(&def, &mut state, 4);
        let err = apply(
            &def,
            &state,
            &ClubCommand::RecordSecret {
                scene: "glade".into(),
                secret_id: "mythic_glimmer".into(),
            },
        )
        .expect_err("requires 5+ patches");
        assert_eq!(err, ClubError::IllegalAction);

        // 5 patches + Luma active in glade -> succeeds and adds Glimmer as #11
        earn_patches(&def, &mut state, 5);
        let outcome = apply(
            &def,
            &state,
            &ClubCommand::RecordSecret {
                scene: "glade".into(),
                secret_id: "mythic_glimmer".into(),
            },
        )
        .expect("discover glimmer");
        state = outcome.state;
        assert!(state.secrets_found.contains("glade:mythic_glimmer"));
        assert!(state.curios.contains("prism_starlight"));
        assert!(state.friends.contains_key(MYTHIC_COMPANION_ID));

        let unlocked_projection = snapshot(&def, &state).expect("unlocked project");
        assert_eq!(unlocked_projection.friends.len(), base_friend_count + 1);
        let glimmer = unlocked_projection
            .friends
            .iter()
            .find(|f| f.id == MYTHIC_COMPANION_ID)
            .expect("Glimmer in Field Guide");
        assert!(glimmer.joined);
        assert_eq!(glimmer.name, "Glimmer");
        assert_eq!(glimmer.companion_type, "Star");
        assert_eq!(glimmer.ability, "Prism shimmer");

        // Glimmer can be selected as active friend
        let selected = apply(
            &def,
            &state,
            &ClubCommand::SelectFriend {
                friend_id: MYTHIC_COMPANION_ID.into(),
            },
        )
        .expect("select glimmer");
        assert_eq!(selected.state.active_friend, MYTHIC_COMPANION_ID);
    }

    #[test]
    fn rumors_appear_for_undiscovered_secrets_and_clear_once_found() {
        let def = load_bundled();
        let mut state = adopt(&def);
        assert!(rumor_for_entity("village", "sign-village", &state).is_some());
        assert!(rumor_for_entity("meadow", "mochi", &state).is_some());
        assert!(rumor_for_entity("cove", "skipper", &state).is_some());
        assert!(rumor_for_entity("orchard", "sign-orchard", &state).is_some());
        assert!(rumor_for_entity("glade", "sign-glade", &state).is_some());

        state
            .secrets_found
            .insert(secret_key("village", "wishing_stump"));
        assert!(rumor_for_entity("village", "sign-village", &state).is_none());
    }
}
