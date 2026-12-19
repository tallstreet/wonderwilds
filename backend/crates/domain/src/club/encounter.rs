//! Trust-based companion encounters and encounter-gated learning steps.
use super::{
    ClubDefinition, ClubEffect, ClubError, ClubLearningStep, ClubState, LearningTarget,
    RULES_VERSION, TrustEncounterState,
};

pub const DEFAULT_TRUST_GOAL: u32 = 3;

pub fn encounter_action(
    def: &ClubDefinition,
    state: &mut ClubState,
    companion_id: &str,
    action: &str,
    _item_id: Option<&str>,
    _ability_friend_id: Option<&str>,
) -> Result<ClubEffect, ClubError> {
    if action.is_empty() || !def.companions.contains_key(companion_id) {
        return Err(ClubError::IllegalAction);
    }
    let companion = &def.companions[companion_id];
    if action == "leave" || action == "retreat" {
        state.active_encounter = None;
        return Ok(ClubEffect::Notice {
            title: "Stepped back".into(),
            text: format!("You give {} plenty of space for now.", companion.name),
        });
    }
    let encounter = state
        .active_encounter
        .get_or_insert_with(|| TrustEncounterState {
            companion_id: companion_id.to_owned(),
            scene: state.scene.clone(),
            trust: 0,
            trust_goal: DEFAULT_TRUST_GOAL,
            step: 0,
            mood: "curious".into(),
            hints_used: 0,
            learning_completed: false,
            log: Vec::new(),
        });
    if encounter.companion_id != companion_id {
        return Err(ClubError::IllegalAction);
    }
    encounter.step = encounter.step.saturating_add(1);
    let trust = encounter.trust;
    let trust_goal = encounter.trust_goal;
    Ok(ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: format!("Meeting {}", companion.name),
        text: format!("{} watches your {action} with curiosity.", companion.name),
        trust,
        trust_goal,
        resolved: false,
    })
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
    let Some(encounter) = state.active_encounter.as_mut() else {
        return Ok(None);
    };
    if encounter.companion_id != companion_id || encounter.scene != state.scene {
        return Ok(None);
    }
    encounter.learning_completed = true;
    encounter.trust = encounter.trust.saturating_add(1).min(encounter.trust_goal);
    let trust = encounter.trust;
    let trust_goal = encounter.trust_goal;
    let name = def
        .companions
        .get(companion_id)
        .map_or("Your new friend", |c| c.name.as_str());
    Ok(Some(ClubEffect::Encounter {
        companion_id: companion_id.to_owned(),
        title: format!("{name} trusts you more!"),
        text: format!("{name} cheers after your practice together."),
        trust,
        trust_goal,
        resolved: false,
    }))
}
