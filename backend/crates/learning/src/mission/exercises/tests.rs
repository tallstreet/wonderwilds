use super::*;
#[test]
fn all_current_questions_validate_and_accept_only_private_solutions() {
    let bank = bank();
    assert_eq!(bank.schema_version, "1.0");
    assert_eq!(bank.review_status, "pending");
    assert!(!bank.release_enabled);
    assert_eq!(bank.skills.len(), 856);
    for skill in &bank.skills {
        for exercise in &skill.exercises {
            assert!(!exercise.facet.is_empty());
            for item in &exercise.items {
                let task = PublicTask::Question {
                    exercise_id: exercise.id.clone(),
                    interaction: item.interaction.clone(),
                    stimuli: item.stimuli.clone(),
                };
                let wire = serde_json::to_value(&task).unwrap();
                wonderwilds_contracts::validate("MissionTask", &wire)
                    .unwrap_or_else(|e| panic!("{}: {:?}", exercise.id, e));
                assert!(item.hints.len() >= 2);
                if let Some(answer) = &item.answer {
                    let mut answer = if answer.get("rule").is_some() {
                        let objects = item.interaction["items"].as_array().unwrap();
                        let targets = item.interaction["targets"].as_array().unwrap();
                        json!({"kind":"assign","assignments":objects.iter().enumerate().map(|(i,o)|json!({"objectId":o["id"],"targetId":targets[i%targets.len()]["id"]})).collect::<Vec<_>>()})
                    } else {
                        answer.clone()
                    };
                    for field in [
                        "sourceScoring",
                        "sourceInput",
                        "acceptedSequences",
                        "acceptedMappings",
                    ] {
                        answer.as_object_mut().unwrap().remove(field);
                    }
                    wonderwilds_contracts::validate("MissionLearningAnswer", &answer).unwrap();
                    let answer: MissionAnswer = serde_json::from_value(answer).unwrap();
                    assert_eq!(
                        assess(item, &answer),
                        Ok(true),
                        "{} {}",
                        exercise.id,
                        item.semantic_id
                    );
                } else {
                    assert_eq!(item.interaction["kind"], "workshop");
                }
            }
        }
    }
}
#[test]
fn full_seeds_are_stable_and_do_not_reinterpret_variants() {
    for node in CurriculumGraph::load().unwrap().nodes() {
        let first = activity(&node.id, 0, "a").unwrap();
        let again = activity(&node.id, 0, "a").unwrap();
        assert_eq!(first.view, again.view);
        assert_ne!(
            first.view.variant_id,
            activity(&node.id, 24, "a").unwrap().view.variant_id
        );
    }
}
#[test]
fn numeric_equivalence_is_exact_and_malformed_answers_are_rejected() {
    let item = Item {
        title: "Test".into(),
        prompt: "Test".into(),
        representation: "text".into(),
        stimuli: vec![],
        interaction: json!({"kind":"number_entry","fields":[{"id":"a","label":"A","format":"fraction"}]}),
        answer: Some(json!({"kind":"numbers","values":[{"fieldId":"a","value":"1/2"}]})),
        hints: vec!["Hint".into()],
        worked_example: None,
        explanation: "Half".into(),
        semantic_id: "half".into(),
    };
    for value in ["2/4", "0.5", "0.50", "1,000/2,000"] {
        assert_eq!(
            assess(
                &item,
                &MissionAnswer::Numbers {
                    values: vec![NumberEntry {
                        field_id: "a".into(),
                        value: value.into()
                    }]
                }
            ),
            Ok(true)
        );
    }
    for value in [
        "1/0", "NaN", "Infinity", "1+1", "0.5.0", "", ",", ",,,", "2 .45", "1 / 2",
    ] {
        assert_eq!(
            assess(
                &item,
                &MissionAnswer::Numbers {
                    values: vec![NumberEntry {
                        field_id: "a".into(),
                        value: value.into()
                    }]
                }
            ),
            Err(MissionError::InvalidAnswer)
        );
    }
    let integer_item = Item {
        title: "Thousands".into(),
        prompt: "Thousands".into(),
        representation: "text".into(),
        stimuli: vec![],
        interaction: json!({"kind":"number_entry","fields":[{"id":"a","label":"A","format":"integer"}]}),
        answer: Some(json!({"kind":"numbers","values":[{"fieldId":"a","value":"12500"}]})),
        hints: vec!["Hint".into()],
        worked_example: None,
        explanation: "12500".into(),
        semantic_id: "thousands".into(),
    };
    for value in ["12500", "12,500", "1,2,500"] {
        assert_eq!(
            assess(
                &integer_item,
                &MissionAnswer::Numbers {
                    values: vec![NumberEntry {
                        field_id: "a".into(),
                        value: value.into()
                    }]
                }
            ),
            Ok(true)
        );
    }
    let decimal_item = Item {
        title: "Decimal".into(),
        prompt: "Decimal".into(),
        representation: "text".into(),
        stimuli: vec![],
        interaction: json!({"kind":"number_entry","fields":[{"id":"a","label":"A","format":"decimal"}]}),
        answer: Some(json!({"kind":"numbers","values":[{"fieldId":"a","value":"-1234.5"}]})),
        hints: vec!["Hint".into()],
        worked_example: None,
        explanation: "-1234.5".into(),
        semantic_id: "decimal".into(),
    };
    assert_eq!(
        assess(
            &decimal_item,
            &MissionAnswer::Numbers {
                values: vec![NumberEntry {
                    field_id: "a".into(),
                    value: "-1,234.50".into()
                }]
            }
        ),
        Ok(true)
    );
    assert_eq!(
        assess(
            &item,
            &MissionAnswer::Numbers {
                values: vec![NumberEntry {
                    field_id: "other".into(),
                    value: "1/2".into()
                }]
            }
        ),
        Err(MissionError::InvalidAnswer)
    );
}

#[test]
fn public_order_and_choice_ids_do_not_encode_the_private_solution() {
    for skill in ["M05", "M10", "M13", "EY106"] {
        let mut positions = BTreeSet::new();
        for seed in 0..36 {
            let activity = activity(skill, seed, "runtime-keys").unwrap();
            if let AssessmentKey::Question(item) = &activity.key
                && let Some(answer) = &item.answer
            {
                if answer.get("rule").is_some() {
                    continue;
                }
                let typed: MissionAnswer = serde_json::from_value(answer.clone()).unwrap();
                assert_eq!(assess(item, &typed), Ok(true));
                if let Some(id) = answer.get("choiceId").and_then(Value::as_str) {
                    positions.insert(id.to_owned());
                }
            }
        }
        if skill == "M05" {
            assert!(
                positions.len() > 1,
                "correct choice stuck in one public position"
            );
        }
    }
}
#[test]
fn mixed_numbers_accept_equivalent_fractional_parts() {
    let skill = bank()
        .skills
        .iter()
        .find(|s| s.skill_id == "MY502")
        .unwrap();
    let item = &skill
        .exercises
        .iter()
        .find(|e| e.id.ends_with(".mixed_number"))
        .unwrap()
        .items[0];
    let expected = item.answer.as_ref().unwrap();
    let mut value = expected.clone();
    value["values"][1]["value"] = json!(
        (expected["values"][1]["value"]
            .as_str()
            .unwrap()
            .parse::<u32>()
            .unwrap()
            * 2)
        .to_string()
    );
    value["values"][2]["value"] = json!(
        (expected["values"][2]["value"]
            .as_str()
            .unwrap()
            .parse::<u32>()
            .unwrap()
            * 2)
        .to_string()
    );
    assert_eq!(
        assess(item, &serde_json::from_value(value).unwrap()),
        Ok(true)
    );
}

#[test]
fn replacement_text_and_money_preserve_declared_notation() {
    let items = || {
        bank()
            .skills
            .iter()
            .filter(|s| s.skill_id.contains('-'))
            .flat_map(|s| &s.exercises)
            .flat_map(|e| &e.items)
    };
    let text = items()
        .find(|i| {
            i.answer.as_ref().is_some_and(|a| {
                a["sourceScoring"]["normalisation"]["case_sensitive"] == true
                    && a["value"].as_str().is_some_and(|v| v.to_lowercase() != v)
            })
        })
        .unwrap();
    let expected = text.answer.as_ref().unwrap()["value"].as_str().unwrap();
    assert_eq!(
        assess(
            text,
            &MissionAnswer::Text {
                value: expected.to_lowercase()
            }
        ),
        Ok(false)
    );
    assert_eq!(
        assess(
            text,
            &MissionAnswer::Text {
                value: format!(" {expected} ")
            }
        ),
        Ok(true)
    );
    let money = items()
        .find(|i| {
            i.answer.as_ref().is_some_and(|a| {
                a["sourceScoring"]["format_constraints"]["decimal_places_required"] == 2
            })
        })
        .unwrap();
    let expected = money.answer.as_ref().unwrap()["values"][0]["value"]
        .as_str()
        .unwrap();
    let answer = |value: String| MissionAnswer::Numbers {
        values: vec![NumberEntry {
            field_id: "value".into(),
            value,
        }],
    };
    assert_eq!(assess(money, &answer(expected.into())), Ok(true));
    assert_eq!(assess(money, &answer(format!("{expected}0"))), Ok(false));
    assert_eq!(
        assess(money, &answer("1/2".into())),
        Err(MissionError::InvalidAnswer)
    );
}

#[test]
fn worked_example_and_hints_never_leak_current_item_explanation_or_use_boilerplate() {
    let old_boilerplate = [
        "Read the question again. What information do you have?",
        "Try a smaller example or explore the idea with a grown-up.",
    ];
    for skill in bank().skills.iter().filter(|s| s.skill_id.contains('-')) {
        let act = activity(&skill.skill_id, 0, "support-check").unwrap();
        let explanation = act.explanation();
        let worked = act.help(SupportKind::WorkedExample, 0).unwrap();
        assert!(
            !worked.is_empty() && worked.len() <= 500,
            "{}: worked example length out of bounds",
            skill.skill_id
        );
        assert_ne!(
            worked, explanation,
            "{}: worked example leaked item explanation",
            skill.skill_id
        );
        for idx in 0..2 {
            let hint = act.help(SupportKind::Hint, idx).unwrap();
            assert!(
                !hint.is_empty() && hint.len() <= 500,
                "{}: hint {idx} length out of bounds",
                skill.skill_id
            );
            assert!(
                !old_boilerplate.contains(&hint.as_str()),
                "{}: hint {idx} used old boilerplate",
                skill.skill_id
            );
        }
    }
}
