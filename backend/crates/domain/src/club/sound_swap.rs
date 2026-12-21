//! Server-authoritative one-sound-at-a-time word-chain decoding activity with Scuttle the crab.
//!
//! Each step swaps a single sound tile (`shop -> hop -> hot -> shot -> shut`).
//! A missed reading never penalizes the learner: the server returns only the
//! single changed tile index and its sound hint so the UI can softly light up
//! and play that sound without a harsh buzzer.

use super::{ClubDefinition, ClubEffect, ClubError, ClubState, done, finish_mission};
use serde::{Deserialize, Serialize};

pub const SOUND_SWAP_MISSION_ID: &str = "sound-swap";

#[derive(Clone, Copy, Debug)]
pub struct SoundSwapStepDef {
    pub word: &'static str,
    pub tiles: &'static [&'static str],
    pub changed_index: Option<usize>,
    pub previous_tile: Option<&'static str>,
    pub sound_hint: &'static str,
}

pub const DEFAULT_CHAIN: &[SoundSwapStepDef] = &[
    SoundSwapStepDef {
        word: "shop",
        tiles: &["sh", "o", "p"],
        changed_index: None,
        previous_tile: None,
        sound_hint: "sh",
    },
    SoundSwapStepDef {
        word: "hop",
        tiles: &["h", "o", "p"],
        changed_index: Some(0),
        previous_tile: Some("sh"),
        sound_hint: "h",
    },
    SoundSwapStepDef {
        word: "hot",
        tiles: &["h", "o", "t"],
        changed_index: Some(2),
        previous_tile: Some("p"),
        sound_hint: "t",
    },
    SoundSwapStepDef {
        word: "shot",
        tiles: &["sh", "o", "t"],
        changed_index: Some(0),
        previous_tile: Some("h"),
        sound_hint: "sh",
    },
    SoundSwapStepDef {
        word: "shut",
        tiles: &["sh", "u", "t"],
        changed_index: Some(1),
        previous_tile: Some("o"),
        sound_hint: "u",
    },
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundSwapState {
    pub mission_id: String,
    pub scene: String,
    pub step: u32,
    pub total: u32,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub missed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_hint: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundSwapProjection {
    pub mission_id: String,
    pub scene: String,
    pub step: u32,
    pub total: u32,
    pub tiles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_tile: Option<String>,
    #[serde(default)]
    pub missed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_hint: Option<String>,
}

pub fn is_sound_swap_mission(mission_id: &str) -> bool {
    mission_id == SOUND_SWAP_MISSION_ID
}

pub fn chain_for(mission_id: &str) -> Option<&'static [SoundSwapStepDef]> {
    if is_sound_swap_mission(mission_id) {
        Some(DEFAULT_CHAIN)
    } else {
        None
    }
}

pub fn start(mission_id: &str, scene: &str) -> Result<(SoundSwapState, ClubEffect), ClubError> {
    let chain = chain_for(mission_id).ok_or(ClubError::IllegalAction)?;
    let total = chain.len() as u32;
    let active = SoundSwapState {
        mission_id: mission_id.to_owned(),
        scene: scene.to_owned(),
        step: 0,
        total,
        attempts: 0,
        missed: false,
        highlight_index: None,
        sound_hint: None,
    };
    let effect = ClubEffect::SoundSwap {
        mission_id: mission_id.to_owned(),
        step: 0,
        total,
        missed: false,
        highlight_index: None,
        sound_hint: None,
        resolved: false,
    };
    Ok((active, effect))
}

pub fn resume_or_start(state: &mut ClubState, mission_id: &str) -> Result<ClubEffect, ClubError> {
    if let Some(existing) = state
        .active_sound_swap
        .as_ref()
        .filter(|a| a.mission_id == mission_id && a.scene == state.scene)
        && let Some(chain) = chain_for(mission_id)
        && (existing.step as usize) < chain.len()
    {
        return Ok(ClubEffect::SoundSwap {
            mission_id: existing.mission_id.clone(),
            step: existing.step,
            total: chain.len() as u32,
            missed: existing.missed,
            highlight_index: existing.highlight_index,
            sound_hint: existing.sound_hint.clone(),
            resolved: false,
        });
    }
    let (active, effect) = start(mission_id, &state.scene)?;
    state.active_sound_swap = Some(active);
    Ok(effect)
}

pub fn project(active: &SoundSwapState) -> Option<SoundSwapProjection> {
    let chain = chain_for(&active.mission_id)?;
    let step_def = chain.get(active.step as usize)?;
    Some(SoundSwapProjection {
        mission_id: active.mission_id.clone(),
        scene: active.scene.clone(),
        step: active.step,
        total: chain.len() as u32,
        tiles: step_def.tiles.iter().map(|t| (*t).to_owned()).collect(),
        changed_index: step_def.changed_index.map(|i| i as u32),
        previous_tile: step_def.previous_tile.map(str::to_owned),
        missed: active.missed,
        highlight_index: active.highlight_index,
        sound_hint: active.sound_hint.clone(),
    })
}

pub fn matches_target(spoken: &str, target: &str) -> bool {
    let target_lower = target.to_ascii_lowercase();
    let cleaned: String = spoken
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    cleaned
        .split_whitespace()
        .any(|token| token == target_lower)
}

pub fn apply_action(
    def: &ClubDefinition,
    state: &mut ClubState,
    mission_id: &str,
    action: &str,
    spoken: Option<&str>,
) -> Result<ClubEffect, ClubError> {
    let chain = chain_for(mission_id).ok_or(ClubError::IllegalAction)?;
    let mission = def
        .missions
        .iter()
        .find(|m| m.id == mission_id)
        .ok_or(ClubError::IllegalAction)?;
    if state.scene != mission.area {
        return Err(ClubError::IllegalAction);
    }

    match action {
        "close" => {
            state.active_sound_swap = None;
            Ok(ClubEffect::Notice {
                title: "Sound-swap paused".into(),
                text: "Scuttle will keep the sound tiles ready by the river whenever you return."
                    .into(),
            })
        }
        "replay" => {
            let (active, effect) = start(mission_id, &state.scene)?;
            state.active_sound_swap = Some(active);
            Ok(effect)
        }
        "answer" => {
            let spoken_text = spoken.map(str::trim).filter(|s| !s.is_empty());
            let Some(spoken_text) = spoken_text else {
                return Err(ClubError::IllegalAction);
            };
            let active = state
                .active_sound_swap
                .as_mut()
                .filter(|a| a.mission_id == mission_id && a.scene == state.scene)
                .ok_or(ClubError::IllegalAction)?;
            let step_def = chain
                .get(active.step as usize)
                .ok_or(ClubError::IllegalAction)?;
            active.attempts = active.attempts.saturating_add(1);

            if matches_target(spoken_text, step_def.word) {
                let next_step = active.step.saturating_add(1);
                let total = chain.len() as u32;
                if next_step >= total {
                    state.active_sound_swap = None;
                    if !done(state, mission_id) {
                        return finish_mission(def, state, mission_id);
                    }
                    return Ok(ClubEffect::SoundSwap {
                        mission_id: mission_id.to_owned(),
                        step: total,
                        total,
                        missed: false,
                        highlight_index: None,
                        sound_hint: None,
                        resolved: true,
                    });
                }
                active.step = next_step;
                active.missed = false;
                active.highlight_index = None;
                active.sound_hint = None;
                Ok(ClubEffect::SoundSwap {
                    mission_id: mission_id.to_owned(),
                    step: next_step,
                    total,
                    missed: false,
                    highlight_index: None,
                    sound_hint: None,
                    resolved: false,
                })
            } else {
                let highlight = step_def.changed_index.unwrap_or(0) as u32;
                let hint = step_def.sound_hint.to_owned();
                let step = active.step;
                let total = chain.len() as u32;
                active.missed = true;
                active.highlight_index = Some(highlight);
                active.sound_hint = Some(hint.clone());
                Ok(ClubEffect::SoundSwap {
                    mission_id: mission_id.to_owned(),
                    step,
                    total,
                    missed: true,
                    highlight_index: Some(highlight),
                    sound_hint: Some(hint),
                    resolved: false,
                })
            }
        }
        _ => Err(ClubError::IllegalAction),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_target_requires_whole_word_and_rejects_one_sound_confusions() {
        assert!(matches_target("shop", "shop"));
        assert!(matches_target("  Shop! ", "shop"));
        assert!(matches_target("the word is hop", "hop"));
        assert!(!matches_target("shop", "hop"));
        assert!(!matches_target("hop", "hot"));
        assert!(!matches_target("hot", "shot"));
        assert!(!matches_target("shot", "shut"));
        assert!(!matches_target("", "shop"));
    }

    #[test]
    fn default_chain_swaps_one_sound_at_a_time() {
        assert_eq!(DEFAULT_CHAIN.len(), 5);
        assert_eq!(DEFAULT_CHAIN[0].word, "shop");
        assert_eq!(DEFAULT_CHAIN[1].word, "hop");
        assert_eq!(DEFAULT_CHAIN[1].changed_index, Some(0));
        assert_eq!(DEFAULT_CHAIN[2].word, "hot");
        assert_eq!(DEFAULT_CHAIN[2].changed_index, Some(2));
        assert_eq!(DEFAULT_CHAIN[3].word, "shot");
        assert_eq!(DEFAULT_CHAIN[3].changed_index, Some(0));
        assert_eq!(DEFAULT_CHAIN[4].word, "shut");
        assert_eq!(DEFAULT_CHAIN[4].changed_index, Some(1));
    }

    #[test]
    fn scuttle_sound_swap_mission_guides_misses_gently_rewards_once_and_replays() {
        let json = include_str!("../../../../../content/club/bundled.v1.json");
        let def: ClubDefinition = serde_json::from_str(json).expect("valid club JSON");
        super::super::validate(&def).expect("valid club content");

        let mut state = super::super::adopt(&def);

        // First talk to Scuttle introduces the sound-swap mission.
        let intro = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::Interact {
                entity_id: "scuttle".into(),
                position: None,
            },
        )
        .expect("intro talk");
        assert!(matches!(intro.effect, ClubEffect::Dialogue { .. }));
        state = intro.state;
        assert!(state.started.contains(SOUND_SWAP_MISSION_ID));
        assert_eq!(state.active_sound_swap, None);

        // Second talk starts the server-authoritative sound-swap chain at step 0 ("shop").
        let started = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::Interact {
                entity_id: "scuttle".into(),
                position: None,
            },
        )
        .expect("start sound swap");
        assert!(matches!(
            started.effect,
            ClubEffect::SoundSwap {
                step: 0,
                total: 5,
                missed: false,
                resolved: false,
                ..
            }
        ));
        state = started.state;
        let snap0 = super::super::snapshot(&def, &state).expect("snap0");
        let active0 = snap0.active_sound_swap.expect("active sound swap");
        assert_eq!(active0.tiles, vec!["sh", "o", "p"]);
        assert_eq!(active0.changed_index, None);

        // Reading "shop" advances to "hop" (index 0 swapped from "sh" to "h").
        let s1 = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::SoundSwapAction {
                mission_id: SOUND_SWAP_MISSION_ID.into(),
                action: "answer".into(),
                spoken: Some("shop".into()),
            },
        )
        .expect("answer shop");
        assert!(matches!(
            s1.effect,
            ClubEffect::SoundSwap {
                step: 1,
                missed: false,
                ..
            }
        ));
        state = s1.state;

        // Talking to Scuttle again after a reload mid-chain resumes at step 1 without discarding progress.
        let resumed = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::Interact {
                entity_id: "scuttle".into(),
                position: None,
            },
        )
        .expect("resume mid-chain");
        assert!(matches!(
            resumed.effect,
            ClubEffect::SoundSwap {
                step: 1,
                total: 5,
                missed: false,
                resolved: false,
                ..
            }
        ));
        state = resumed.state;
        assert_eq!(state.active_sound_swap.as_ref().unwrap().step, 1);

        // Missing "hop" by reading "shop" highlights ONLY tile 0 with sound hint "h" and does not advance.
        let miss = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::SoundSwapAction {
                mission_id: SOUND_SWAP_MISSION_ID.into(),
                action: "answer".into(),
                spoken: Some("shop".into()),
            },
        )
        .expect("miss hop");
        match miss.effect {
            ClubEffect::SoundSwap {
                step,
                missed,
                highlight_index,
                sound_hint,
                resolved,
                ..
            } => {
                assert_eq!(step, 1);
                assert!(missed);
                assert_eq!(highlight_index, Some(0));
                assert_eq!(sound_hint.as_deref(), Some("h"));
                assert!(!resolved);
            }
            other => panic!("expected SoundSwap miss effect, got {other:?}"),
        }
        state = miss.state;
        assert!(!state.completed.contains(SOUND_SWAP_MISSION_ID));

        // Reading the remaining chain ("hop" -> "hot" -> "shot" -> "shut") completes the mission and grants rewards.
        for word in ["hop", "hot", "shot"] {
            let next = super::super::apply(
                &def,
                &state,
                &super::super::ClubCommand::SoundSwapAction {
                    mission_id: SOUND_SWAP_MISSION_ID.into(),
                    action: "answer".into(),
                    spoken: Some(word.into()),
                },
            )
            .expect("advance chain");
            assert!(matches!(
                next.effect,
                ClubEffect::SoundSwap {
                    missed: false,
                    resolved: false,
                    ..
                }
            ));
            state = next.state;
        }

        let finish = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::SoundSwapAction {
                mission_id: SOUND_SWAP_MISSION_ID.into(),
                action: "answer".into(),
                spoken: Some("shut".into()),
            },
        )
        .expect("finish chain");
        match finish.effect {
            ClubEffect::Reward {
                patch,
                gift,
                growth,
                ..
            } => {
                assert_eq!(patch.as_deref(), Some("sound-swap"));
                assert_eq!(gift.as_deref(), Some("shell"));
                assert!(growth.xp >= 18);
            }
            other => panic!("expected Reward effect on first completion, got {other:?}"),
        }
        state = finish.state;
        assert!(state.completed.contains(SOUND_SWAP_MISSION_ID));
        assert_eq!(state.active_sound_swap, None);
        let xp_after_first = *state.friends.get(&state.active_friend).unwrap();
        let shells_after_first = *state.gifts.get("shell").unwrap();

        // Talking to Scuttle again after completion starts a replay without duplicate rewards.
        let replay = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::Interact {
                entity_id: "scuttle".into(),
                position: None,
            },
        )
        .expect("replay start");
        assert!(matches!(
            replay.effect,
            ClubEffect::SoundSwap {
                step: 0,
                resolved: false,
                ..
            }
        ));
        state = replay.state;
        for word in ["shop", "hop", "hot", "shot"] {
            state = super::super::apply(
                &def,
                &state,
                &super::super::ClubCommand::SoundSwapAction {
                    mission_id: SOUND_SWAP_MISSION_ID.into(),
                    action: "answer".into(),
                    spoken: Some(word.into()),
                },
            )
            .expect("replay step")
            .state;
        }
        let replay_done = super::super::apply(
            &def,
            &state,
            &super::super::ClubCommand::SoundSwapAction {
                mission_id: SOUND_SWAP_MISSION_ID.into(),
                action: "answer".into(),
                spoken: Some("shut".into()),
            },
        )
        .expect("replay finish");
        assert!(matches!(
            replay_done.effect,
            ClubEffect::SoundSwap {
                step: 5,
                total: 5,
                resolved: true,
                ..
            }
        ));
        state = replay_done.state;
        assert_eq!(
            *state.friends.get(&state.active_friend).unwrap(),
            xp_after_first
        );
        assert_eq!(*state.gifts.get("shell").unwrap(), shells_after_first);
    }
}
