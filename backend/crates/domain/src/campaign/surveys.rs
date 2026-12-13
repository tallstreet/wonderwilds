use super::*;

struct Survey {
    id: &'static str,
    location: &'static str,
    unlock: &'static [&'static str],
    markers: [&'static str; 2],
    routes: [&'static str; 3],
    safe: &'static str,
    reward: &'static str,
}

const SURVEYS: [Survey; 3] = [
    Survey {
        id: "bridge",
        location: "bridge_bank",
        unlock: &["bridge_complete"],
        markers: ["Read the bank post", "Read the lantern post"],
        routes: ["Low bank", "Stone steps", "Lantern bend"],
        safe: "Stone steps",
        reward: "berry",
    },
    Survey {
        id: "picnic",
        location: "picnic_clearing",
        unlock: &["survey:bridge:reported"],
        markers: ["Read the stump post", "Read the blanket post"],
        routes: ["Stump path", "Blanket path", "Fern path"],
        safe: "Fern path",
        reward: "wood",
    },
    Survey {
        id: "garden",
        location: "flower_garden",
        unlock: &["survey:picnic:reported", "bloom_complete"],
        markers: ["Read the water post", "Read the bee post"],
        routes: ["Hedge walk", "Channel walk", "Blossom walk"],
        safe: "Hedge walk",
        reward: "glow_pebble",
    },
];

pub(super) fn actions(state: &CampaignState) -> Vec<ActionDefinition> {
    let Some(survey) = SURVEYS.iter().find(|survey| {
        survey.location == state.location
            && survey.unlock.iter().all(|flag| state.flags.contains(*flag))
    }) else {
        return vec![];
    };
    let base = format!("survey:{}", survey.id);
    let puzzle_id = format!("survey_{}", survey.id);
    let mission = format!("side-survey-{}", survey.id);
    let reported = format!("{base}:reported");
    let solved = format!("puzzle:{puzzle_id}:solved");
    let clue_flags = [format!("{base}:first"), format!("{base}:second")];
    let action = |step: &str, label: &str, kind: &str| ActionDefinition {
        id: format!("{base}:{step}"),
        label: label.into(),
        location: survey.location.into(),
        requires_flags: survey.unlock.iter().map(|flag| (*flag).into()).collect(),
        forbids_flags: vec![reported.clone()],
        mission: mission.clone(),
        kind: kind.into(),
        costs: BTreeMap::new(),
        rewards: BTreeMap::new(),
        grants_flags: vec![],
        encounter: None,
        recruit: None,
        dialogue: vec![],
        grant_id: String::new(),
        learning_context: None,
        learning: false,
        choices: vec![],
        puzzle: None,
        recipient: None,
        milestone: None,
        field_ability: None,
        field_method: None,
        discovery_for: None,
    };
    let mut actions: Vec<_> = ["first", "second"]
        .into_iter()
        .zip(survey.markers)
        .zip(&clue_flags)
        .map(|((step, label), flag)| {
            let mut clue = action(step, label, "observe");
            clue.forbids_flags.push(flag.clone());
            clue.grants_flags.push(flag.clone());
            clue
        })
        .collect();
    for (index, route) in survey.routes.iter().enumerate() {
        let mut select = action(&format!("route-{}", index + 1), route, "puzzle");
        select.requires_flags.extend(clue_flags.clone());
        select.forbids_flags.push(solved.clone());
        select.puzzle = Some(PuzzleEffect {
            id: puzzle_id.clone(),
            operation: "set_first".into(),
            value: Some((*route).into()),
            goal: None,
        });
        actions.push(select);
    }
    let mut check = action("check", "Check this route", "puzzle");
    check.requires_flags.extend(clue_flags);
    check.forbids_flags.push(solved.clone());
    check.puzzle = Some(PuzzleEffect {
        id: puzzle_id,
        operation: "check".into(),
        value: None,
        goal: Some(BTreeMap::from([("first".into(), survey.safe.into())])),
    });
    actions.push(check);
    let mut report = action("report", "Publish this trail map", "deliver");
    report.requires_flags.push(solved);
    report.grant_id = format!("{base}:reward");
    report.rewards.insert(survey.reward.into(), 1);
    report.grants_flags.push(reported);
    actions.push(report);
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surveys_are_optional_persisted_and_reward_each_report_once_on_both_versions() {
        for pack in [
            include_str!("../../../../../content/campaign/runtime.initial.v1.json"),
            include_str!("../../../../../content/campaign/runtime.v1.json"),
        ] {
            let def: CampaignDefinition = serde_json::from_str(pack).unwrap();
            let mut state = adopt(&def);
            let owned = [CompanionProjection {
                id: "pip".into(),
                level: 1,
            }];
            let action = |state: &CampaignState, id: &str| {
                apply(
                    &def,
                    state,
                    &CampaignCommand::Action {
                        action_id: id.into(),
                    },
                    &owned,
                    false,
                )
            };
            state.starter = Some("pip".into());
            state.team = vec!["pip".into()];
            assert!(action(&state, "survey:bridge:first").is_err());
            state.flags.insert("bridge_complete".into());
            state.location = "picnic_clearing".into();
            assert!(action(&state, "survey:picnic:first").is_err());
            assert!(action(&state, "survey:bridge:first").is_err());

            for (id, location, correct, incorrect, reward) in [
                ("bridge", "bridge_bank", 2, 1, "berry"),
                ("picnic", "picnic_clearing", 3, 2, "wood"),
                ("garden", "flower_garden", 1, 3, "glow_pebble"),
            ] {
                let key = |step: &str| format!("survey:{id}:{step}");
                let puzzle = |flag: &str| format!("puzzle:survey_{id}:{flag}");
                state.location = location.into();
                if id == "garden" {
                    assert!(action(&state, &key("first")).is_err());
                    state.flags.insert("bloom_complete".into());
                }
                assert!(action(&state, &key("check")).is_err());
                state = action(&state, &key("second")).unwrap().state;
                assert!(action(&state, &key("second")).is_err());
                assert!(action(&state, &key("route-1")).is_err());
                state = serde_json::from_value(serde_json::to_value(state).unwrap()).unwrap();
                assert!(state.flags.contains(&key("second")));
                state = action(&state, &key("first")).unwrap().state;
                let view = snapshot(&def, &state, &owned).unwrap();
                let check = view
                    .legal_actions
                    .iter()
                    .find(|a| a.id == key("check"))
                    .unwrap();
                assert!(check.puzzle.as_ref().unwrap().goal.is_none());
                assert!(action(&state, &key("report")).is_err());
                state = action(&state, &key(&format!("route-{incorrect}")))
                    .unwrap()
                    .state;
                state = action(&state, &key("check")).unwrap().state;
                assert!(state.flags.contains(&puzzle("blocked")));
                assert!(action(&state, &key("report")).is_err());
                state = action(&state, &key(&format!("route-{correct}")))
                    .unwrap()
                    .state;
                assert!(!state.flags.contains(&puzzle("blocked")));
                state = action(&state, &key("check")).unwrap().state;
                assert!(state.flags.contains(&puzzle("solved")));
                let before = state.items.get(reward).copied().unwrap_or(0);
                let outcome = action(&state, &key("report")).unwrap();
                assert_eq!(outcome.grants, [key("reward")]);
                state = outcome.state;
                assert_eq!(state.items[reward], before + 1);
                assert!(action(&state, &key("report")).is_err());
                assert!(
                    !snapshot(&def, &state, &owned)
                        .unwrap()
                        .legal_actions
                        .iter()
                        .any(|a| a.mission == format!("side-survey-{id}"))
                );
                assert_eq!(state.content_version, def.version);
            }
        }
    }
}
