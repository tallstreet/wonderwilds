//! Trust-based companion encounters and encounter-gated learning steps.
use super::{
    ClubDefinition, ClubEffect, ClubError, ClubLearningStep, ClubState, LearningTarget,
    RULES_VERSION, TrustEncounterState, collectible_items, grow,
};

pub const DEFAULT_TRUST_GOAL: u32 = 80;
pub const MAX_TRUST: u32 = 100;
pub const MAX_ENCOUNTER_TURNS: u32 = 5;
pub const CALM_DURATION: u32 = 2;
pub const BASE_RECRUIT_XP: u32 = 12;
pub const GOLDEN_BONUS_XP: u32 = 24;
pub const MAX_LOG_ENTRIES: usize = 12;

const WAVE_TRUST: u32 = 10;
const BASE_TREAT_TRUST: u32 = 15;
const FAVORITE_TREAT_TRUST: u32 = 30;
const UPGRADED_TREAT_TRUST: u32 = 45;
const UPGRADED_FAVORITE_TREAT_TRUST: u32 = 55;
const BASE_ABILITY_TRUST: u32 = 15;
const SOOTHING_ABILITY_TRUST: u32 = 20;
const CALM_BONUS_TRUST: u32 = 10;
const SPARK_INDEPENDENT_TRUST: u32 = 40;
const SPARK_SUPPORTED_TRUST: u32 = 25;

impl TrustEncounterState {
    pub fn is_calm(&self) -> bool {
        self.mood.starts_with("calm") || self.mood == "golden:calm"
    }

    pub fn calm_turns(&self) -> u32 {
        if let Some(rest) = self.mood.strip_prefix("calm:") {
            rest.parse::<u32>().unwrap_or(1)
        } else if self.mood == "calm" || self.mood == "golden:calm" {
            1
        } else {
            0
        }
    }

    pub fn in_golden_turn(&self) -> bool {
        self.mood == "golden" || self.mood == "golden:calm"
    }

    pub fn turns_left(&self) -> u32 {
        if self.in_golden_turn() {
            1
        } else {
            MAX_ENCOUNTER_TURNS.saturating_sub(self.step)
        }
    }

    pub fn ready_to_befriend(&self) -> bool {
        self.trust >= DEFAULT_TRUST_GOAL && !self.in_golden_turn()
    }

    pub fn golden_bonus_available(&self) -> bool {
        self.trust >= DEFAULT_TRUST_GOAL && !self.in_golden_turn()
    }
}

fn push_log(encounter: &mut TrustEncounterState, entry: String) {
    encounter.log.push(entry);
    if encounter.log.len() > MAX_LOG_ENTRIES {
        let excess = encounter.log.len() - MAX_LOG_ENTRIES;
        encounter.log.drain(0..excess);
    }
}

fn is_upgraded_treat(def: &ClubDefinition, state: &ClubState, item_id: &str) -> bool {
    let lower = item_id.to_ascii_lowercase();
    lower.contains("super")
        || lower.contains("ultra")
        || lower.contains("golden")
        || lower.contains("special")
        || lower.contains("royal")
        || lower.contains("crafted")
        || lower.contains("tart")
        || lower.contains("jam")
        || lower.contains("pie")
        || state.traded_items.contains_key(item_id)
        || def.curios.contains_key(item_id)
}

fn is_soothing_type(companion_type: &str) -> bool {
    matches!(
        companion_type.to_ascii_lowercase().as_str(),
        "dream" | "star" | "mist"
    )
}

pub fn start_encounter(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
) -> Result<ClubEffect, ClubError> {
    let companion = def
        .companions
        .get(companion_id)
        .ok_or(ClubError::IllegalAction)?;
    if state.friends.contains_key(companion_id) {
        return Err(ClubError::IllegalAction);
    }
    if let Some(existing) = state.active_encounter.as_ref() {
        if existing.companion_id != companion_id {
            return Err(ClubError::IllegalAction);
        }
        if existing.scene == state.scene {
            return Ok(ClubEffect::Encounter {
                companion_id: companion_id.to_owned(),
                title: format!("Meeting {}", companion.name),
                text: format!(
                    "{} peeks out curiously ({}/{} trust).",
                    companion.name, existing.trust, existing.trust_goal
                ),
                trust: existing.trust,
                trust_goal: existing.trust_goal,
                resolved: false,
            });
        }
    }
    let home_note = if companion.home == state.scene {
        format!(
            "A shy wild {} peeks out from its favorite habitat!",
            companion.name
        )
    } else {
        format!("A shy wild {} pauses along the trail!", companion.name)
    };
    let encounter = TrustEncounterState {
        companion_id: companion_id.to_owned(),
        scene: state.scene.clone(),
        trust: 0,
        trust_goal: DEFAULT_TRUST_GOAL,
        step: 0,
        mood: "curious".into(),
        hints_used: 0,
        learning_completed: false,
        log: vec![home_note.clone()],
    };
    state.active_encounter = Some(encounter);
    Ok(ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: format!("Meeting {}", companion.name),
        text: home_note,
        trust: 0,
        trust_goal: DEFAULT_TRUST_GOAL,
        resolved: false,
    })
}

fn complete_recruitment(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    golden: bool,
) -> Result<ClubEffect, ClubError> {
    let companion = def
        .companions
        .get(companion_id)
        .ok_or(ClubError::IllegalAction)?;
    state.friends.entry(companion_id.to_owned()).or_insert(0);
    state.active_encounter = None;
    let xp = if golden {
        BASE_RECRUIT_XP + GOLDEN_BONUS_XP
    } else {
        BASE_RECRUIT_XP
    };
    let active_friend = state.active_friend.clone();
    let growth = grow(def, state, xp, &active_friend)?;
    let (title, text) = if golden {
        let keepsake = format!("golden_keepsake_{companion_id}");
        state.curios.insert(keepsake);
        (
            format!("Golden Trust! {} joined your Rescue Club!", companion.name),
            format!(
                "{} bounded right over with a rare Golden Keepsake! Your bond shines bright (+{} friendship XP).",
                companion.name, growth.xp
            ),
        )
    } else {
        (
            format!("{} joined your Rescue Club!", companion.name),
            format!(
                "{} trusts you completely and is ready to explore Clover Valley by your side (+{} friendship XP).",
                companion.name, growth.xp
            ),
        )
    };
    Ok(ClubEffect::Reward {
        speaker: companion.name.clone(),
        title,
        text,
        portrait: companion.art.clone(),
        item: None,
        patch: None,
        joined: Some(companion_id.to_owned()),
        gift: None,
        quest: None,
        finale: false,
        training: false,
        collected: None,
        growth,
    })
}

fn scurry_effect(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    trust: u32,
    trust_goal: u32,
    from_golden: bool,
) -> ClubEffect {
    let name = def
        .companions
        .get(companion_id)
        .map_or("The shy critter", |c| c.name.as_str());
    state.active_encounter = None;
    let text = if from_golden {
        format!(
            "{name} felt a little shy on the Golden Trust turn and scurried back into the bushes. Don't worry — you can always meet {name} again on the trail!"
        )
    } else {
        format!(
            "{name} scurried back into the bushes to rest. No worries — you can always find {name} again on the trail!"
        )
    };
    ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: format!("{name} scurried into the bushes!"),
        text,
        trust,
        trust_goal,
        resolved: true,
    }
}

fn resolve_after_action(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    action_title: String,
    action_text: String,
    advance_turn: bool,
    was_calm: bool,
) -> Result<ClubEffect, ClubError> {
    let Some(encounter) = state.active_encounter.as_mut() else {
        return Err(ClubError::IllegalAction);
    };
    if encounter.in_golden_turn() {
        let trust = encounter.trust;
        let trust_goal = encounter.trust_goal;
        if trust >= MAX_TRUST {
            return complete_recruitment(def, state, companion_id, true);
        }
        return Ok(scurry_effect(
            def,
            state,
            companion_id,
            trust,
            trust_goal,
            true,
        ));
    }
    if advance_turn {
        encounter.step = encounter.step.saturating_add(1);
        let remaining_calm = encounter.calm_turns();
        if remaining_calm > 1 {
            encounter.mood = format!("calm:{}", remaining_calm - 1);
        } else if remaining_calm == 1 {
            // Calm protected this turn; if we were at the turn limit, keep 1 turn left.
            if encounter.step >= MAX_ENCOUNTER_TURNS {
                encounter.step = MAX_ENCOUNTER_TURNS.saturating_sub(1);
            }
            encounter.mood = if encounter.trust >= DEFAULT_TRUST_GOAL {
                "ready".into()
            } else {
                "curious".into()
            };
        }
    }
    let trust = encounter.trust;
    let trust_goal = encounter.trust_goal;
    if advance_turn && encounter.step >= MAX_ENCOUNTER_TURNS && trust < DEFAULT_TRUST_GOAL {
        if was_calm {
            encounter.step = MAX_ENCOUNTER_TURNS.saturating_sub(1);
        } else {
            return Ok(scurry_effect(
                def,
                state,
                companion_id,
                trust,
                trust_goal,
                false,
            ));
        }
    }
    if !encounter.is_calm() {
        encounter.mood = if encounter.trust >= DEFAULT_TRUST_GOAL {
            "ready".into()
        } else if encounter.turns_left() <= 1 {
            "skittish".into()
        } else {
            "curious".into()
        };
    }
    Ok(ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: action_title,
        text: action_text,
        trust,
        trust_goal,
        resolved: false,
    })
}

pub fn encounter_action(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    action: &str,
    item_id: Option<&str>,
    ability_friend_id: Option<&str>,
) -> Result<ClubEffect, ClubError> {
    if action.is_empty() || !def.companions.contains_key(companion_id) {
        return Err(ClubError::IllegalAction);
    }
    let companion = def.companions[companion_id].clone();
    if action == "leave" || action == "retreat" {
        state.active_encounter = None;
        return Ok(ClubEffect::Notice {
            title: "Stepped back".into(),
            text: format!("You give {} plenty of space for now.", companion.name),
        });
    }
    if state.friends.contains_key(companion_id) {
        return Err(ClubError::IllegalAction);
    }
    if matches!(action, "start" | "approach") {
        return start_encounter(def, state, companion_id);
    }
    if action == "wave" && state.active_encounter.is_none() {
        start_encounter(def, state, companion_id)?;
    }
    let Some(current) = state.active_encounter.as_ref() else {
        return Err(ClubError::IllegalAction);
    };
    if current.companion_id != companion_id || current.scene != state.scene {
        return Err(ClubError::IllegalAction);
    }

    match action {
        "wave" => {
            let was_calm = current.is_calm();
            let gain = if was_calm { WAVE_TRUST + 5 } else { WAVE_TRUST };
            let enc = state.active_encounter.as_mut().unwrap();
            enc.trust = enc.trust.saturating_add(gain).min(MAX_TRUST);
            let text = format!(
                "{} tilts its head at your friendly wave (+{gain} trust).",
                companion.name
            );
            push_log(enc, text.clone());
            resolve_after_action(
                def,
                state,
                companion_id,
                format!("Waved at {}", companion.name),
                text,
                true,
                was_calm,
            )
        }
        "treat" | "offer_treat" => {
            let item_key = item_id.ok_or(ClubError::IllegalAction)?;
            let item = def.items.get(item_key).ok_or(ClubError::IllegalAction)?;
            if !collectible_items(def).contains(item_key) {
                return Err(ClubError::IllegalAction);
            }
            if state.gifts.get(item_key).copied().unwrap_or(0) == 0 {
                return Ok(ClubEffect::Notice {
                    title: "No treats left".into(),
                    text: format!(
                        "You don't have a {} in your satchel right now.",
                        item.name.to_lowercase()
                    ),
                });
            }
            if let Some(entry) = state.gifts.get_mut(item_key) {
                *entry = entry.saturating_sub(1);
            }
            let was_calm = current.is_calm();
            let favorite = item.area.as_deref() == Some(companion.home.as_str());
            let upgraded = is_upgraded_treat(def, state, item_key);
            let base = match (upgraded, favorite) {
                (true, true) => UPGRADED_FAVORITE_TREAT_TRUST,
                (true, false) => UPGRADED_TREAT_TRUST,
                (false, true) => FAVORITE_TREAT_TRUST,
                (false, false) => BASE_TREAT_TRUST,
            };
            let raw_gain = base + if was_calm { CALM_BONUS_TRUST } else { 0 };
            let (gain, _) =
                super::affinity::boosted_trust_for_encounter(def, state, &companion_id, raw_gain);
            let enc = state.active_encounter.as_mut().unwrap();
            enc.trust = enc.trust.saturating_add(gain).min(MAX_TRUST);
            let flavor = if upgraded && favorite {
                format!(
                    "{} adores your special favorite {}! (+{gain} trust)",
                    companion.name,
                    item.name.to_lowercase()
                )
            } else if upgraded {
                format!(
                    "{} loves the special crafted {}! (+{gain} trust)",
                    companion.name,
                    item.name.to_lowercase()
                )
            } else if favorite {
                format!(
                    "{} happily munches its regional favorite {}! (+{gain} trust)",
                    companion.name,
                    item.name.to_lowercase()
                )
            } else {
                format!(
                    "{} nibbles the {} with growing trust (+{gain} trust).",
                    companion.name,
                    item.name.to_lowercase()
                )
            };
            push_log(enc, flavor.clone());
            resolve_after_action(
                def,
                state,
                companion_id,
                format!("Offered {}", item.name),
                flavor,
                true,
                was_calm,
            )
        }
        "ability" => {
            let helper_id = ability_friend_id.unwrap_or(&state.active_friend).to_owned();
            if !state.friends.contains_key(&helper_id) {
                return Err(ClubError::IllegalAction);
            }
            let helper = def
                .companions
                .get(&helper_id)
                .ok_or(ClubError::IllegalAction)?
                .clone();
            if state.ability_charges == 0 {
                return Ok(ClubEffect::Notice {
                    title: "Out of ability charges".into(),
                    text: "Rest at camp to recharge your companions' abilities.".into(),
                });
            }
            state.ability_charges = state.ability_charges.saturating_sub(1);
            let was_calm = current.is_calm();
            let in_golden = current.in_golden_turn();
            let gain = if is_soothing_type(&helper.companion_type) {
                SOOTHING_ABILITY_TRUST
            } else {
                BASE_ABILITY_TRUST
            };
            let enc = state.active_encounter.as_mut().unwrap();
            enc.trust = enc.trust.saturating_add(gain).min(MAX_TRUST);
            if !in_golden {
                enc.mood = format!("calm:{CALM_DURATION}");
            }
            let text = format!(
                "{} used {}! {} feels calm and safe for {CALM_DURATION} turns (+{gain} trust).",
                helper.name, helper.ability, companion.name
            );
            push_log(enc, text.clone());
            resolve_after_action(
                def,
                state,
                companion_id,
                format!("{} used {}", helper.name, helper.ability),
                text,
                false,
                was_calm || !in_golden,
            )
        }
        "spark" => Ok(ClubEffect::Learning {
            target: LearningTarget::Encounter {
                companion_id: companion_id.to_owned(),
            },
            label: format!("Learning Spark with {}", companion.name),
            introduction: format!(
                "Practice together to earn a big trust surge with {}!",
                companion.name
            ),
        }),
        "befriend" => {
            if !current.ready_to_befriend() {
                return Err(ClubError::IllegalAction);
            }
            complete_recruitment(def, state, companion_id, false)
        }
        "golden_bonus" => {
            if !current.golden_bonus_available() {
                return Err(ClubError::IllegalAction);
            }
            let was_calm = current.is_calm();
            let enc = state.active_encounter.as_mut().unwrap();
            if enc.trust >= MAX_TRUST {
                enc.trust = 85;
            }
            enc.trust_goal = MAX_TRUST;
            enc.mood = if was_calm {
                "golden:calm".into()
            } else {
                "golden".into()
            };
            let trust = enc.trust;
            let text = format!(
                "Golden Trust turn! Reach {MAX_TRUST} trust in 1 final move to earn a rare Golden Keepsake and bonus XP with {} — or {} will scurry back into the bushes!",
                companion.name, companion.name
            );
            push_log(enc, text.clone());
            Ok(ClubEffect::Encounter {
                companion_id: companion_id.to_owned(),
                title: format!("Golden Trust with {}!", companion.name),
                text,
                trust,
                trust_goal: MAX_TRUST,
                resolved: false,
            })
        }
        _ => Err(ClubError::IllegalAction),
    }
}

pub fn learning_step(
    def: &ClubDefinition,
    state: &ClubState,
    companion_id: &str,
    revision: u64,
) -> Result<ClubLearningStep, ClubError> {
    let encounter = state
        .active_encounter
        .as_ref()
        .filter(|enc| enc.companion_id == companion_id && enc.scene == state.scene)
        .ok_or(ClubError::IllegalAction)?;
    let companion = def
        .companions
        .get(companion_id)
        .ok_or(ClubError::IllegalAction)?;
    Ok(ClubLearningStep {
        target: LearningTarget::Encounter {
            companion_id: companion_id.to_owned(),
        },
        club_revision: revision,
        content_version: def.version.clone(),
        rules_version: RULES_VERSION.into(),
        recipient: state.active_friend.clone(),
        scene: encounter.scene.clone(),
        label: format!("Earn {}'s trust", companion.name),
        introduction: format!(
            "Practice together to help {} feel right at home.",
            companion.name
        ),
    })
}

pub fn complete_learning(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
) -> Result<Option<ClubEffect>, ClubError> {
    complete_learning_with_support(def, state, companion_id, true)
}

pub fn complete_learning_with_support(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    independent: bool,
) -> Result<Option<ClubEffect>, ClubError> {
    let Some(encounter) = state.active_encounter.as_mut() else {
        return Ok(None);
    };
    if encounter.companion_id != companion_id || encounter.scene != state.scene {
        return Ok(None);
    }
    let was_calm = encounter.is_calm();
    let in_golden = encounter.in_golden_turn();
    let base = if independent {
        SPARK_INDEPENDENT_TRUST
    } else {
        SPARK_SUPPORTED_TRUST
    };
    let raw_gain = base + if was_calm { CALM_BONUS_TRUST } else { 0 };
    let (gain, _) =
        super::affinity::boosted_trust_for_encounter(def, state, companion_id, raw_gain);
    let Some(encounter) = state.active_encounter.as_mut() else {
        return Ok(None);
    };
    encounter.learning_completed = true;
    encounter.trust = encounter.trust.saturating_add(gain).min(MAX_TRUST);
    let trust = encounter.trust;
    let trust_goal = encounter.trust_goal;
    let name = def
        .companions
        .get(companion_id)
        .map_or("Your new friend", |c| c.name.as_str())
        .to_owned();
    let text = if independent {
        format!(
            "Learning Spark! You solved it on your own and {name} beamed with trust (+{gain} trust)!"
        )
    } else {
        format!(
            "Learning Spark together! Working through the puzzle helped {name} feel safe (+{gain} trust)."
        )
    };
    push_log(encounter, text.clone());
    if in_golden {
        if trust >= MAX_TRUST {
            return Ok(Some(complete_recruitment(def, state, companion_id, true)?));
        }
        return Ok(Some(scurry_effect(
            def,
            state,
            companion_id,
            trust,
            trust_goal,
            true,
        )));
    }
    if !encounter.is_calm() && encounter.trust >= DEFAULT_TRUST_GOAL {
        encounter.mood = "ready".into();
    }
    Ok(Some(ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: format!("{name} trusts you more!"),
        text,
        trust,
        trust_goal,
        resolved: false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::{
        ClubCommand, ClubState, EntityDef, apply, complete_learning_with_support, learning_step,
        snapshot, starter::adopt_with_starter, upgrade_compatible,
    };

    fn load_club_def() -> ClubDefinition {
        let raw = include_str!("../../../../../content/club/bundled.v1.json");
        serde_json::from_str(raw).expect("valid club definition JSON")
    }

    fn cmd(companion_id: &str, action: &str) -> ClubCommand {
        ClubCommand::EncounterAction {
            companion_id: companion_id.into(),
            action: action.into(),
            item_id: None,
            ability_friend_id: None,
        }
    }

    #[test]
    fn start_leave_and_invalid_actions() {
        let def = load_club_def();
        let state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");

        // Cannot encounter an already-joined companion
        assert_eq!(
            apply(&def, &state, &cmd("pip", "start")).unwrap_err(),
            ClubError::IllegalAction
        );
        // Cannot encounter unknown companion
        assert_eq!(
            apply(&def, &state, &cmd("unknown_cat", "start")).unwrap_err(),
            ClubError::IllegalAction
        );
        // Cannot befriend without an active encounter
        assert_eq!(
            apply(&def, &state, &cmd("mochi", "befriend")).unwrap_err(),
            ClubError::IllegalAction
        );

        let started = apply(&def, &state, &cmd("mochi", "start")).expect("start mochi");
        assert!(matches!(
            started.effect,
            ClubEffect::Encounter {
                trust: 0,
                trust_goal: DEFAULT_TRUST_GOAL,
                resolved: false,
                ..
            }
        ));
        let enc = started.state.active_encounter.as_ref().expect("active");
        assert_eq!(enc.turns_left(), MAX_ENCOUNTER_TURNS);
        assert!(!enc.is_calm());
        assert!(!enc.ready_to_befriend());
        assert!(!enc.golden_bonus_available());

        // Cannot befriend or golden_bonus before threshold
        assert_eq!(
            apply(&def, &started.state, &cmd("mochi", "befriend")).unwrap_err(),
            ClubError::IllegalAction
        );
        assert_eq!(
            apply(&def, &started.state, &cmd("mochi", "golden_bonus")).unwrap_err(),
            ClubError::IllegalAction
        );
        // Cannot start another companion while active
        assert_eq!(
            apply(&def, &started.state, &cmd("skipper", "start")).unwrap_err(),
            ClubError::IllegalAction
        );
        // Unknown action rejected
        assert_eq!(
            apply(&def, &started.state, &cmd("mochi", "invalid_move")).unwrap_err(),
            ClubError::IllegalAction
        );

        let left = apply(&def, &started.state, &cmd("mochi", "leave")).expect("leave");
        assert!(left.state.active_encounter.is_none());
        assert!(matches!(left.effect, ClubEffect::Notice { .. }));
    }

    #[test]
    fn treat_tiers_and_empty_satchel_notice() {
        let def = load_club_def();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        // Stock: 1 regular treat (sunberry), 1 regional favorite for mochi (bellflower), 1 upgraded (traded) treat (shell)
        *state.gifts.entry("sunberry".into()).or_insert(0) = 1;
        *state.gifts.entry("bellflower".into()).or_insert(0) = 1;
        *state.gifts.entry("shell".into()).or_insert(0) = 1;
        state.traded_items.insert("shell".into(), 1);

        state = apply(&def, &state, &cmd("mochi", "start")).unwrap().state;

        // Regular treat -> +15 base trust (+23 with Clover Valley 1.5x STAB)
        let out = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "mochi".into(),
                action: "treat".into(),
                item_id: Some("sunberry".into()),
                ability_friend_id: None,
            },
        )
        .unwrap();
        state = out.state;
        assert_eq!(state.active_encounter.as_ref().unwrap().trust, 23);
        assert_eq!(state.gifts["sunberry"], 0);

        // Empty treat -> Notice, no turn consumed
        let step_before = state.active_encounter.as_ref().unwrap().step;
        let empty_out = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "mochi".into(),
                action: "treat".into(),
                item_id: Some("sunberry".into()),
                ability_friend_id: None,
            },
        )
        .unwrap();
        assert!(matches!(empty_out.effect, ClubEffect::Notice { .. }));
        assert_eq!(
            empty_out.state.active_encounter.as_ref().unwrap().step,
            step_before
        );

        // Regional favorite treat -> +30 base (+45 with STAB, total 68)
        state = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "mochi".into(),
                action: "treat".into(),
                item_id: Some("bellflower".into()),
                ability_friend_id: None,
            },
        )
        .unwrap()
        .state;
        assert_eq!(state.active_encounter.as_ref().unwrap().trust, 68);

        // Upgraded/crafted treat -> +45 base (+68 with STAB, capped at 100, ready to befriend!)
        state = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "mochi".into(),
                action: "treat".into(),
                item_id: Some("shell".into()),
                ability_friend_id: None,
            },
        )
        .unwrap()
        .state;
        let enc = state.active_encounter.as_ref().unwrap();
        assert_eq!(enc.trust, MAX_TRUST);
        assert!(enc.ready_to_befriend());
        assert!(enc.golden_bonus_available());
    }

    #[test]
    fn calming_ability_boosts_trust_prevents_scurry_and_uses_charges() {
        let def = load_club_def();
        let mut state = adopt_with_starter(&def, Some("mochi")).expect("adopt mochi");
        *state.gifts.entry("sunberry".into()).or_insert(0) = 2;

        state = apply(&def, &state, &cmd("skipper", "start")).unwrap().state;
        let charges_before = state.ability_charges;

        // Mochi's Dream chime -> soothing (+20 trust), calm for 2 turns, consumes 1 charge, no turn lost
        state = apply(&def, &state, &cmd("skipper", "ability"))
            .unwrap()
            .state;
        assert_eq!(state.ability_charges, charges_before - 1);
        let enc = state.active_encounter.as_ref().unwrap();
        assert_eq!(enc.trust, 20);
        assert!(enc.is_calm());
        assert_eq!(enc.calm_turns(), 2);
        assert_eq!(enc.turns_left(), MAX_ENCOUNTER_TURNS);

        // Regular treat while calm -> (15 + 10) * 1.5 STAB = +38 (total 58), calm drops to 1
        state = apply(
            &def,
            &state,
            &ClubCommand::EncounterAction {
                companion_id: "skipper".into(),
                action: "treat".into(),
                item_id: Some("sunberry".into()),
                ability_friend_id: None,
            },
        )
        .unwrap()
        .state;
        let enc = state.active_encounter.as_ref().unwrap();
        assert_eq!(enc.trust, 58);
        assert_eq!(enc.calm_turns(), 1);

        // Depleted charges -> Notice without consuming a turn
        state.ability_charges = 0;
        let out = apply(&def, &state, &cmd("skipper", "ability")).unwrap();
        assert!(matches!(out.effect, ClubEffect::Notice { .. }));
        assert_eq!(
            out.state.active_encounter.as_ref().unwrap().step,
            state.active_encounter.as_ref().unwrap().step
        );
    }

    #[test]
    fn learning_spark_distinguishes_independent_and_supported_trust() {
        let def = load_club_def();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        state = apply(&def, &state, &cmd("mochi", "start")).unwrap().state;

        // Spark returns ClubEffect::Learning
        let spark_out = apply(&def, &state, &cmd("mochi", "spark")).unwrap();
        assert!(matches!(
            spark_out.effect,
            ClubEffect::Learning {
                target: LearningTarget::Encounter { .. },
                ..
            }
        ));

        let step = learning_step(
            &def,
            &state,
            &LearningTarget::Encounter {
                companion_id: "mochi".into(),
            },
            1,
        )
        .expect("legal learning step");

        // Independent completion -> +40 base trust (+60 with Clover Valley 1.5x STAB)
        let mut independent_state = state.clone();
        complete_learning_with_support(&def, &mut independent_state, &step, true)
            .unwrap()
            .expect("applied");
        assert_eq!(
            independent_state.active_encounter.as_ref().unwrap().trust,
            crate::club::affinity::apply_stab_multiplier(SPARK_INDEPENDENT_TRUST)
        );
        assert!(
            independent_state
                .active_encounter
                .as_ref()
                .unwrap()
                .learning_completed
        );

        // Supported completion -> +25 base trust (+38 with Clover Valley 1.5x STAB)
        let mut supported_state = state;
        complete_learning_with_support(&def, &mut supported_state, &step, false)
            .unwrap()
            .expect("applied");
        assert_eq!(
            supported_state.active_encounter.as_ref().unwrap().trust,
            crate::club::affinity::apply_stab_multiplier(SPARK_SUPPORTED_TRUST)
        );
        assert!(
            supported_state
                .active_encounter
                .as_ref()
                .unwrap()
                .learning_completed
        );
    }

    #[test]
    fn befriend_now_guarantees_recruit_and_awards_xp() {
        let def = load_club_def();
        let mut state = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        state = apply(&def, &state, &cmd("mochi", "start")).unwrap().state;
        let step = learning_step(
            &def,
            &state,
            &LearningTarget::Encounter {
                companion_id: "mochi".into(),
            },
            1,
        )
        .unwrap();
        // Two independent sparks with STAB -> capped at MAX_TRUST (>= 80)
        complete_learning_with_support(&def, &mut state, &step, true).unwrap();
        complete_learning_with_support(&def, &mut state, &step, true).unwrap();
        assert_eq!(state.active_encounter.as_ref().unwrap().trust, MAX_TRUST);

        let rec = apply(&def, &state, &cmd("mochi", "befriend")).expect("befriend");
        assert!(rec.state.friends.contains_key("mochi"));
        assert!(rec.state.active_encounter.is_none());
        assert_eq!(rec.state.friends["pip"], BASE_RECRUIT_XP);
        assert!(matches!(
            rec.effect,
            ClubEffect::Reward {
                joined: Some(ref id),
                ..
            } if id == "mochi"
        ));
    }

    #[test]
    fn golden_bonus_succeeds_with_keepsake_or_scurries_and_allows_retry() {
        let def = load_club_def();
        let mut base = adopt_with_starter(&def, Some("pip")).expect("adopt pip");
        *base.gifts.entry("bellflower".into()).or_insert(0) = 2;
        base = apply(&def, &base, &cmd("mochi", "start")).unwrap().state;
        let step = learning_step(
            &def,
            &base,
            &LearningTarget::Encounter {
                companion_id: "mochi".into(),
            },
            1,
        )
        .unwrap();
        complete_learning_with_support(&def, &mut base, &step, true).unwrap();
        complete_learning_with_support(&def, &mut base, &step, true).unwrap();
        // Now at 80 trust. Enter Golden Trust!
        let golden = apply(&def, &base, &cmd("mochi", "golden_bonus")).expect("enter golden");
        assert!(
            golden
                .state
                .active_encounter
                .as_ref()
                .unwrap()
                .in_golden_turn()
        );
        // Cannot back out to normal befriend once committed to golden turn
        assert_eq!(
            apply(&def, &golden.state, &cmd("mochi", "befriend")).unwrap_err(),
            ClubError::IllegalAction
        );

        // Path A: Succeed with regional favorite treat (80 + 30 -> 100)
        let won = apply(
            &def,
            &golden.state,
            &ClubCommand::EncounterAction {
                companion_id: "mochi".into(),
                action: "treat".into(),
                item_id: Some("bellflower".into()),
                ability_friend_id: None,
            },
        )
        .expect("golden win");
        assert!(won.state.friends.contains_key("mochi"));
        assert!(won.state.curios.contains("golden_keepsake_mochi"));
        assert_eq!(won.state.friends["pip"], BASE_RECRUIT_XP + GOLDEN_BONUS_XP);
        assert!(won.state.active_encounter.is_none());

        // Path B: Fail golden turn with weak wave (80 + 10 = 90 < 100) -> scurry, never lost permanently!
        let scurried = apply(&def, &golden.state, &cmd("mochi", "wave")).expect("scurry");
        assert!(!scurried.state.friends.contains_key("mochi"));
        assert!(scurried.state.active_encounter.is_none());
        assert!(matches!(
            scurried.effect,
            ClubEffect::Encounter { resolved: true, .. }
        ));

        // Can immediately re-encounter Mochi on the trail!
        let retry = apply(&def, &scurried.state, &cmd("mochi", "start")).expect("re-encounter");
        assert!(retry.state.active_encounter.is_some());
    }

    #[test]
    fn wild_companion_interact_travel_cleanup_and_backward_compat() {
        let mut def = load_club_def();
        def.scenes
            .get_mut("village")
            .unwrap()
            .entities
            .push(EntityDef {
                id: "wild_mochi".into(),
                kind: "wild_companion".into(),
                x: 120,
                y: 120,
                to: None,
                item: None,
                name: Some("Shy Mochi".into()),
                label: None,
                role: None,
                sprite: Some("mochi".into()),
                dialogue: None,
            });

        // Deserialize legacy ClubState JSON without active_encounter or new fields
        let legacy_json = serde_json::json!({
            "content_version": def.version,
            "rules_version": RULES_VERSION,
            "scene": "village",
            "active_friend": "pip",
            "friends": { "pip": 0 },
            "gifts": {},
            "harvested": {},
            "discovered": [],
            "started": [],
            "completed": [],
            "training_sessions": 0
        });
        let legacy: ClubState = serde_json::from_value(legacy_json).expect("legacy deserializes");
        let upgraded = upgrade_compatible(&def, &legacy).expect("upgrades cleanly");
        assert!(upgraded.active_encounter.is_none());

        // Interact with wild_companion starts encounter
        let started = apply(
            &def,
            &upgraded,
            &ClubCommand::Interact {
                entity_id: "wild_mochi".into(),
                position: None,
            },
        )
        .expect("wild interact");
        assert_eq!(
            started
                .state
                .active_encounter
                .as_ref()
                .unwrap()
                .companion_id,
            "mochi"
        );
        // Snapshot validates cleanly
        let proj = snapshot(&def, &started.state).expect("snapshot projects");
        assert!(proj.active_encounter.is_some());

        // Traveling clears active_encounter
        let traveled = apply(
            &def,
            &started.state,
            &ClubCommand::Travel {
                to: "meadow".into(),
                position: None,
            },
        )
        .expect("travel");
        assert!(traveled.state.active_encounter.is_none());
    }

    #[test]
    fn turn_limit_scurries_unless_calmed_and_allows_re_encounter() {
        let def = load_club_def();
        let mut state = adopt_with_starter(&def, Some("mochi")).expect("adopt mochi");
        state = apply(&def, &state, &cmd("skipper", "start")).unwrap().state;

        // 4 waves leave 1 turn and skittish mood
        for _ in 0..4 {
            state = apply(&def, &state, &cmd("skipper", "wave")).unwrap().state;
        }
        assert_eq!(state.active_encounter.as_ref().unwrap().turns_left(), 1);
        assert_eq!(state.active_encounter.as_ref().unwrap().mood, "skittish");

        // Branch A: 5th wave without calm -> scurries back into bushes
        let scurried = apply(&def, &state, &cmd("skipper", "wave")).unwrap();
        assert!(scurried.state.active_encounter.is_none());
        assert!(matches!(
            scurried.effect,
            ClubEffect::Encounter { resolved: true, .. }
        ));
        // Can re-encounter immediately
        let retry = apply(&def, &scurried.state, &cmd("skipper", "start")).unwrap();
        assert!(retry.state.active_encounter.is_some());

        // Branch B: Calm with Mochi's Dream chime on last turn prevents scurry on the 5th turn!
        let calmed = apply(&def, &state, &cmd("skipper", "ability"))
            .unwrap()
            .state;
        assert!(calmed.active_encounter.as_ref().unwrap().is_calm());
        let survived = apply(&def, &calmed, &cmd("skipper", "wave")).unwrap();
        assert!(survived.state.active_encounter.is_some());
        assert!(matches!(
            survived.effect,
            ClubEffect::Encounter {
                resolved: false,
                ..
            }
        ));
    }
}
