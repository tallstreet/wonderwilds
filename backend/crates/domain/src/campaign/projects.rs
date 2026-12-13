use super::*;
fn value(s: &CampaignState, id: &str, field: &str, default: u32) -> u32 {
    let prefix = format!("project:{id}:{field}:");
    s.flags
        .iter()
        .find_map(|f| f.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(default)
}
fn set(s: &mut CampaignState, id: &str, field: &str, value: u32) {
    let prefix = format!("project:{id}:{field}:");
    s.flags.retain(|f| !f.starts_with(&prefix));
    s.flags.insert(format!("{prefix}{value}"));
}
fn mark(s: &mut CampaignState, id: &str, field: &str) {
    s.flags.insert(format!("project:{id}:{field}"));
}
fn has(s: &CampaignState, id: &str, field: &str) -> bool {
    s.flags.contains(&format!("project:{id}:{field}"))
}
fn require(ok: bool) -> Result<(), CampaignError> {
    if ok {
        Ok(())
    } else {
        Err(CampaignError::IllegalAction)
    }
}

/// Different finite mechanics share only persistence and completion/reward plumbing.
pub(super) fn play(s: &mut CampaignState, id: &str, movement: &str) -> Result<bool, CampaignError> {
    let parts: Vec<_> = movement.split(':').collect();
    let arg = |index| {
        parts
            .get(index)
            .copied()
            .ok_or(CampaignError::IllegalAction)
    };
    match id {
        "trial_echo" => match arg(0)? {
            "echo_ring" => {
                let step = value(s, id, "signal", 0);
                let expected = ["two", "one", "three"];
                require(expected.get(step as usize).copied() == Some(arg(1)?))?;
                set(s, id, "signal", step + 1);
            }
            "echo_shutter" => {
                require(value(s, id, "signal", 0) == 3 && ["east", "west"].contains(&arg(1)?))?;
                mark(s, id, arg(1)?);
            }
            "echo_send" => {
                require(
                    value(s, id, "signal", 0) == 3 && has(s, id, "east") && has(s, id, "west"),
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        "trial_harvest" => match arg(0)? {
            "mill_gear" => {
                require(matches!(
                    (arg(1)?, arg(2)?),
                    ("left", "small") | ("right", "large")
                ))?;
                mark(s, id, arg(1)?);
            }
            "mill_sort" => {
                require(has(s, id, "left") && has(s, id, "right"))?;
                require(matches!(
                    (arg(1)?, arg(2)?),
                    ("berries", "pantry") | ("wood", "workshop") | ("leaves", "refuge")
                ))?;
                mark(s, id, arg(1)?);
            }
            "mill_run" => {
                require(
                    ["left", "right", "berries", "wood", "leaves"]
                        .iter()
                        .all(|f| has(s, id, f)),
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        "trial_current" => match arg(0)? {
            "raft_rope" => mark(s, id, "rope"),
            "raft_move" => {
                require(has(s, id, "rope"))?;
                let (x, y) = (value(s, id, "x", 0) as i32, value(s, id, "y", 2) as i32);
                let (dx, dy) = match arg(1)? {
                    "north" => (0, -1),
                    "south" => (0, 1),
                    "east" => (1, 0),
                    "west" => (-1, 0),
                    _ => return Err(CampaignError::IllegalAction),
                };
                let (x, y) = (x + dx, y + dy);
                require((0..3).contains(&x) && (0..3).contains(&y) && (x, y) != (1, 1))?;
                set(s, id, "x", x as u32);
                set(s, id, "y", y as u32);
            }
            "raft_board" => {
                require(value(s, id, "x", 0) == 2 && value(s, id, "y", 2) == 0)?;
                mark(s, id, "passenger");
            }
            "raft_land" => {
                require(
                    has(s, id, "passenger")
                        && value(s, id, "x", 0) == 0
                        && value(s, id, "y", 2) == 2,
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        "trial_tide" => match arg(0)? {
            "refuge_place" => {
                let animal = arg(1)?;
                let habitat = arg(2)?;
                require(["crab", "bird", "otter"].contains(&animal))?;
                let n = match habitat {
                    "pool" => 0,
                    "roof" => 1,
                    "bank" => 2,
                    _ => return Err(CampaignError::IllegalAction),
                };
                set(s, id, animal, n);
            }
            "refuge_gate" => {
                let gate = arg(1)?;
                require(["open", "closed"].contains(&gate))?;
                set(s, id, "gate", u32::from(gate == "closed"));
            }
            "refuge_check" => {
                require(
                    value(s, id, "crab", 9) == 0
                        && value(s, id, "bird", 9) == 1
                        && value(s, id, "otter", 9) == 2
                        && value(s, id, "gate", 0) == 1,
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        "trial_beacon" => match arg(0)? {
            "beam_turn" => {
                let mirror = arg(1)?;
                require(["first", "second"].contains(&mirror))?;
                set(s, id, mirror, (value(s, id, mirror, 0) + 1) % 4);
            }
            "beam_shutter" => mark(s, id, "open"),
            "beam_send" => {
                require(
                    value(s, id, "first", 0) == 1
                        && value(s, id, "second", 0) == 3
                        && has(s, id, "open"),
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        "trial_accord" => match arg(0)? {
            "share_adjust" => {
                let region = arg(1)?;
                require(["meadow", "orchard", "cove"].contains(&region))?;
                let amount = value(s, id, region, 0);
                let sum: u32 = ["meadow", "orchard", "cove"]
                    .iter()
                    .map(|r| value(s, id, r, 0))
                    .sum();
                let next = match arg(2)? {
                    "add" if sum < 6 => amount + 1,
                    "remove" if amount > 0 => amount - 1,
                    _ => return Err(CampaignError::IllegalAction),
                };
                set(s, id, region, next);
            }
            "share_return" => mark(s, id, "return"),
            "share_send" => {
                require(
                    ["meadow", "orchard", "cove"]
                        .iter()
                        .all(|r| value(s, id, r, 0) == 2)
                        && has(s, id, "return"),
                )?;
                return Ok(true);
            }
            _ => return Err(CampaignError::IllegalAction),
        },
        _ => return Err(CampaignError::IllegalAction),
    }
    Ok(false)
}
pub(super) fn hint(s: &CampaignState, id: &str) -> Option<String> {
    let command = match id {
        "trial_echo" => match value(s, id, "signal", 0) {
            0 => "echo_ring:two",
            1 => "echo_ring:one",
            2 => "echo_ring:three",
            _ if !has(s, id, "east") => "echo_shutter:east",
            _ if !has(s, id, "west") => "echo_shutter:west",
            _ => "echo_send",
        }
        .into(),
        "trial_harvest" => [
            ("left", "mill_gear:left:small"),
            ("right", "mill_gear:right:large"),
            ("berries", "mill_sort:berries:pantry"),
            ("wood", "mill_sort:wood:workshop"),
            ("leaves", "mill_sort:leaves:refuge"),
        ]
        .iter()
        .find(|(f, _)| !has(s, id, f))
        .map_or("mill_run", |(_, c)| c)
        .to_string(),
        "trial_current" => {
            let (x, y) = (value(s, id, "x", 0), value(s, id, "y", 2));
            if !has(s, id, "rope") {
                "raft_rope"
            } else if !has(s, id, "passenger") {
                if y > 0 && x == 0 {
                    "raft_move:north"
                } else if y == 0 && x < 2 {
                    "raft_move:east"
                } else if x == 2 && y > 0 {
                    "raft_move:north"
                } else if y == 2 {
                    "raft_move:west"
                } else {
                    "raft_board"
                }
            } else if x > 0 && y == 0 {
                "raft_move:west"
            } else if x == 0 && y < 2 {
                "raft_move:south"
            } else if y == 2 && x > 0 {
                "raft_move:west"
            } else if x == 2 {
                "raft_move:south"
            } else {
                "raft_land"
            }
            .into()
        }
        "trial_tide" => if value(s, id, "crab", 9) != 0 {
            "refuge_place:crab:pool"
        } else if value(s, id, "bird", 9) != 1 {
            "refuge_place:bird:roof"
        } else if value(s, id, "otter", 9) != 2 {
            "refuge_place:otter:bank"
        } else if value(s, id, "gate", 0) != 1 {
            "refuge_gate:closed"
        } else {
            "refuge_check"
        }
        .into(),
        "trial_beacon" => if value(s, id, "first", 0) != 1 {
            "beam_turn:first"
        } else if value(s, id, "second", 0) != 3 {
            "beam_turn:second"
        } else if !has(s, id, "open") {
            "beam_shutter"
        } else {
            "beam_send"
        }
        .into(),
        "trial_accord" => {
            if let Some(region) = ["meadow", "orchard", "cove"]
                .iter()
                .find(|r| value(s, id, r, 0) > 2)
            {
                format!("share_adjust:{region}:remove")
            } else if let Some(region) = ["meadow", "orchard", "cove"]
                .iter()
                .find(|r| value(s, id, r, 0) < 2)
            {
                format!("share_adjust:{region}:add")
            } else if !has(s, id, "return") {
                "share_return".into()
            } else {
                "share_send".into()
            }
        }
        _ => return None,
    };
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn definition() -> CampaignDefinition {
        serde_json::from_str(include_str!(
            "../../../../../content/campaign/runtime.v1.json"
        ))
        .unwrap()
    }
    fn owned() -> Vec<CompanionProjection> {
        vec![CompanionProjection {
            id: "pip".into(),
            level: 1,
        }]
    }
    fn state(def: &CampaignDefinition) -> CampaignState {
        let mut s = adopt(def);
        s.starter = Some("pip".into());
        s.team = vec!["pip".into()];
        s.flags.insert("starter_chosen".into());
        s.energy.insert("pip".into(), 0);
        s
    }
    #[test]
    fn every_place_is_reachable_before_any_chapter_and_remote_teleports_are_rejected() {
        let def = definition();
        let s = state(&def);
        let mut queue = vec![s.location.clone()];
        let mut seen = BTreeSet::new();
        while let Some(at) = queue.pop() {
            if !seen.insert(at.clone()) {
                continue;
            }
            let mut here = s.clone();
            here.location = at;
            for target in snapshot(&def, &here, &owned()).unwrap().travel {
                let moved = apply(
                    &def,
                    &here,
                    &CampaignCommand::Travel {
                        location_id: target.clone(),
                    },
                    &owned(),
                    false,
                )
                .unwrap();
                assert!(moved.state.grants.is_empty());
                queue.push(target);
            }
        }
        assert_eq!(seen.len(), def.locations.len());
        assert!(
            apply(
                &def,
                &s,
                &CampaignCommand::Travel {
                    location_id: "observatory".into()
                },
                &owned(),
                false
            )
            .is_err()
        );
        for entry in [
            "echo_tracks",
            "harvest_ledger",
            "current_leaves",
            "tide_tracks",
            "beacon_store",
            "accord_evidence",
        ] {
            let mut here = s.clone();
            here.location = def
                .actions
                .iter()
                .find(|a| a.id == entry)
                .unwrap()
                .location
                .clone();
            assert!(
                snapshot(&def, &here, &owned())
                    .unwrap()
                    .legal_actions
                    .iter()
                    .any(|a| a.id == entry)
            );
        }
    }
    #[test]
    fn later_projects_have_distinct_rules_and_supported_solutions_survive_reload() {
        let def = definition();
        for (id, wrong) in [
            ("trial_echo", "echo_ring:one"),
            ("trial_harvest", "mill_gear:left:large"),
            ("trial_current", "raft_move:east"),
            ("trial_tide", "refuge_check"),
            ("trial_beacon", "beam_send"),
            ("trial_accord", "share_send"),
        ] {
            let mut s = state(&def);
            s.encounter = Some(EncounterState {
                id: id.into(),
                progress: 0,
                pressure: 0,
                turns: 0,
                tool_charges: 3,
                partner_bonus: 0,
                bonus_source: None,
                replay: false,
            });
            let command = |movement: &str| CampaignCommand::EncounterTurn {
                companion_id: "pip".into(),
                movement: movement.into(),
            };
            assert!(
                apply(&def, &s, &command(wrong), &owned(), false).is_err(),
                "{id}"
            );
            for _ in 0..24 {
                if s.encounter.is_none() {
                    break;
                }
                s = apply(&def, &s, &command("guided"), &owned(), false)
                    .unwrap()
                    .state;
                s = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
                check(&def, &s).unwrap();
            }
            assert!(s.encounter.is_none(), "{id}");
            assert!(s.grants.contains(&format!("win:{id}")));
        }
    }
    #[test]
    fn a_project_can_be_left_for_another_chapter_and_resumed_without_replaying_steps() {
        let def = definition();
        let mut s = state(&def);
        s.location = "observatory".into();
        let start = chapters::actions(&def)
            .into_iter()
            .find(|a| a.id == "accord_trial")
            .unwrap();
        s.flags.extend(start.requires_flags);
        let action = |id: &str| CampaignCommand::Action {
            action_id: id.into(),
        };
        s = apply(&def, &s, &action("accord_trial"), &owned(), false)
            .unwrap()
            .state;
        s = apply(
            &def,
            &s,
            &CampaignCommand::EncounterTurn {
                companion_id: "pip".into(),
                movement: "share_adjust:meadow:add".into(),
            },
            &owned(),
            false,
        )
        .unwrap()
        .state;
        s = apply(
            &def,
            &s,
            &CampaignCommand::Travel {
                location_id: "harbour_lookout".into(),
            },
            &owned(),
            false,
        )
        .unwrap()
        .state;
        assert!(s.encounter.is_none());
        assert!(!s.grants.contains("win:trial_accord"));
        s = apply(&def, &s, &action("beacon_store"), &owned(), false)
            .unwrap()
            .state;
        assert!(s.flags.contains("beacon_store_found"));
        s = apply(
            &def,
            &s,
            &CampaignCommand::Travel {
                location_id: "observatory".into(),
            },
            &owned(),
            false,
        )
        .unwrap()
        .state;
        s = apply(&def, &s, &action("accord_trial"), &owned(), false)
            .unwrap()
            .state;
        assert_eq!(value(&s, "trial_accord", "meadow", 0), 1);
    }
    #[test]
    fn discoveries_are_once_only_and_new_learning_steps_require_verified_evidence() {
        let def = definition();
        let actions = chapters::actions(&def);
        for study in actions
            .iter()
            .filter(|a| a.id.starts_with("explore_study_"))
        {
            let mut s = state(&def);
            s.location = study.location.clone();
            s.flags.extend(study.requires_flags.clone());
            let command = CampaignCommand::Action {
                action_id: study.id.clone(),
            };
            assert!(matches!(
                apply(&def, &s, &command, &owned(), false),
                Err(CampaignError::LearningRequired)
            ));
            let saved = apply(&def, &s, &command, &owned(), true).unwrap();
            assert!(saved.state.flags.contains(&study.id));
            assert!(saved.grants.is_empty());
            assert!(apply(&def, &saved.state, &command, &owned(), true).is_err());
        }
        for find in actions.iter().filter(|a| a.id.starts_with("explore_find_")) {
            let mut s = state(&def);
            s.location = find.location.clone();
            let command = CampaignCommand::Action {
                action_id: find.id.clone(),
            };
            let saved = apply(&def, &s, &command, &owned(), false).unwrap();
            assert!(saved.state.flags.contains(&find.id));
            assert!(apply(&def, &saved.state, &command, &owned(), false).is_err());
            s.location = "bridge_bank".into();
            assert!(apply(&def, &s, &command, &owned(), false).is_err());
        }
    }
}
