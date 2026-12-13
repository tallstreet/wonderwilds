//! Draft NSW practice progression, independent of academic mastery and story access.
use super::*;

fn is_zero(v: &u64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Practice {
    /// Latest first-check result per distinct item, bounded to ten.
    pub checks: BTreeMap<String, Check>,
    /// Unique finished items, including explicitly supported exploration.
    pub explored: BTreeSet<String>,
    pub struggles: u8,
    pub review_after: u64,
    pub last_completion: u64,
    /// Sequence of the most recent check displaced by an item repeat or eviction.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub last_displaced_check: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    pub correct: bool,
    pub sequence: u64,
    pub session: String,
}

pub fn record(state: &mut MissionState, o: &MissionObservation) {
    let e = &o.evidence;
    if e.provenance != Provenance::ServerVerified {
        return;
    }
    let p = state.practice.entry(e.skill_id.clone()).or_default();
    if e.event_kind == EventKind::AnswerCheck && e.first_check {
        if e.result == ResultKind::Incorrect {
            p.struggles = p.struggles.saturating_add(1).min(2);
            if p.struggles == 2 {
                p.review_after = e.server_sequence;
            }
        } else if e.result == ResultKind::Correct
            && e.support.hint_count == 0
            && !e.support.worked_example
            && !e.support.read_aloud
        {
            p.struggles = 0;
        }
        if e.result != ResultKind::NotAssessed
            && e.support.hint_count == 0
            && !e.support.worked_example
            && !e.support.read_aloud
        {
            if let Some(previous) = p.checks.insert(
                o.parameter_fingerprint.clone(),
                Check {
                    correct: e.result == ResultKind::Correct,
                    sequence: e.server_sequence,
                    session: e.session_id.clone(),
                },
            ) {
                p.last_displaced_check = p.last_displaced_check.max(previous.sequence);
            }
            if p.checks.len() > 10 {
                let (oldest_key, oldest_seq) = p
                    .checks
                    .iter()
                    .min_by_key(|(_, c)| c.sequence)
                    .map(|(k, c)| (k.clone(), c.sequence))
                    .unwrap();
                p.checks.remove(&oldest_key);
                p.last_displaced_check = p.last_displaced_check.max(oldest_seq);
            }
        }
    }
    if o.activity_completed {
        if p.explored.len() < 10 {
            p.explored.insert(o.parameter_fingerprint.clone());
        }
        p.last_completion = e.server_sequence;
    }
}

pub fn ready(p: &Practice) -> bool {
    p.checks.len() == 10 && p.checks.values().filter(|c| c.correct).count() >= 8
}

pub fn completed(skill: &str, state: &MissionState) -> bool {
    state
        .practice
        .get(skill)
        .is_some_and(|p| ready(p) || p.explored.len() >= 10)
}

pub fn summary(skill: &str, state: &MissionState) -> SkillSummary {
    let p = state.practice.get(skill).cloned().unwrap_or_default();
    let ready = ready(&p);
    SkillSummary {
        skill_id: skill.into(),
        status: if ready { Status::PracticeReady } else if !p.checks.is_empty() || !p.explored.is_empty() { Status::Practising } else { Status::Unseen },
        eligible_checks: p.checks.len(), correct_checks: p.checks.values().filter(|c| c.correct).count(),
        distinct_variants: p.checks.len(), distinct_contexts: usize::from(!p.checks.is_empty()), distinct_representations: usize::from(!p.checks.is_empty()),
        distinct_sessions: p.checks.values().map(|c| &c.session).collect::<BTreeSet<_>>().len(),
        blockers: vec!["Draft practice evidence; educator calibration and mastery review remain pending.".into()],
        next_step: if p.struggles >= 2 { "Revisit a prerequisite, then return to this skill." } else if ready { "Ready for related practice after ten distinct checks; this is not certified mastery." } else if p.explored.len() >= 10 { "Explored ten items, including support. Related practice is available; ability is not established by support." } else { "Try ten different items. Help and supported exploration remain available." }.into(),
    }
}

pub fn frontier(
    state: &MissionState,
    subject: Option<&str>,
) -> Result<Vec<SkillProjection>, MissionError> {
    let graph = CurriculumGraph::active().map_err(|_| MissionError::InvalidState)?;
    graph
        .nodes()
        .filter(|n| {
            subject.is_none_or(|s| s == n.subject)
                && !completed(&n.id, state)
                && n.prerequisites.iter().all(|p| completed(p, state))
        })
        .map(|n| projection(n, state))
        .collect()
}

pub fn select(
    state: &MissionState,
    subject: Option<&str>,
    seed: u64,
) -> Result<Option<SkillProjection>, MissionError> {
    let graph = CurriculumGraph::active().map_err(|_| MissionError::InvalidState)?;
    // Revision is a scheduling action, never a reverse edge or revocation of earned progress.
    for node in graph
        .nodes()
        .filter(|n| subject.is_none_or(|s| s == n.subject))
    {
        if let Some(p) = state.practice.get(&node.id).filter(|p| p.struggles >= 2) {
            if let Some(parent) = node
                .prerequisites
                .iter()
                .filter_map(|id| graph.get(id))
                .find(|n| {
                    state
                        .practice
                        .get(&n.id)
                        .is_none_or(|v| v.last_completion <= p.review_after)
                })
            {
                return Ok(Some(projection(parent, state)?));
            }
            if !completed(&node.id, state) {
                return Ok(Some(projection(node, state)?));
            }
        }
    }
    let mut candidates = frontier(state, subject)?;
    if state.practice.is_empty()
        && subject.is_none_or(|s| s == "maths")
        && let Some(root) = candidates.iter().find(|s| s.skill_id == "M-K-001")
    {
        return Ok(Some(root.clone()));
    }
    let year = |id: &str| {
        id.split('-')
            .nth(1)
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0)
    };
    if let Some(earliest) = candidates.iter().map(|s| year(&s.skill_id)).min() {
        candidates.retain(|s| year(&s.skill_id) == earliest);
    }
    // Continue a started skill; rotate items rather than abandoning it after one success.
    if candidates
        .iter()
        .any(|s| state.practice.contains_key(&s.skill_id))
    {
        candidates.retain(|s| state.practice.contains_key(&s.skill_id));
    }
    Ok(if candidates.is_empty() {
        None
    } else {
        Some(candidates[seed as usize % candidates.len()].clone())
    })
}

fn skill_year(n: &SkillNode) -> u8 {
    n.id.split('-')
        .nth(1)
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0)
}

/// Derive an adaptive per-subject year level from the age-based starting year
/// and chronological independent first-check history. Consistently correct
/// answers advance to higher years; consistent mistakes step down to easier
/// years. Purely deterministic and never fabricates mastery.
fn effective_year(
    starting_year: u8,
    subject: &str,
    graph: &CurriculumGraph,
    state: &MissionState,
) -> u8 {
    let displaced_seqs: Vec<u64> = graph
        .nodes()
        .filter(|n| n.subject == subject)
        .filter_map(|n| state.practice.get(&n.id))
        .map(|p| p.last_displaced_check)
        .filter(|seq| *seq > 0)
        .collect();
    let mut history: Vec<(u64, u8, bool)> = graph
        .nodes()
        .filter(|n| n.subject == subject)
        .filter_map(|n| {
            let y = skill_year(n);
            state
                .practice
                .get(&n.id)
                .map(|p| p.checks.values().map(move |c| (c.sequence, y, c.correct)))
        })
        .flatten()
        .collect();
    history.sort_by_key(|(sequence, _, _)| *sequence);

    let mut level = starting_year;
    let mut correct_streak: u8 = 0;
    let mut wrong_streak: u8 = 0;
    let mut prev_sequence: Option<u64> = None;
    for (sequence, item_year, correct) in history {
        if let Some(prev) = prev_sequence
            && displaced_seqs.iter().any(|&d| d > prev && d < sequence)
        {
            correct_streak = 0;
            wrong_streak = 0;
        }
        prev_sequence = Some(sequence);
        if correct {
            wrong_streak = 0;
            if item_year >= level {
                correct_streak = correct_streak.saturating_add(1);
                if correct_streak >= 6 {
                    level = (level + 1).min(6);
                    correct_streak = 0;
                }
            }
        } else {
            correct_streak = 0;
            if item_year <= level {
                wrong_streak = wrong_streak.saturating_add(1);
                if wrong_streak >= 3 {
                    level = level.saturating_sub(1);
                    wrong_streak = 0;
                }
            }
        }
    }
    level
}

/// Age places practice in a draft school-year band; it never completes prerequisites.
/// Three distinct independent successes move scheduling forward within a year,
/// six consecutive independent successes advance to a higher year level, and
/// repeated mistakes step backwards to prerequisites and lower year levels
/// without changing the ten-item readiness policy or mastery evidence.
pub fn select_for_age(
    state: &MissionState,
    age: Option<u8>,
    subject: Option<&str>,
    seed: u64,
) -> Result<Option<SkillProjection>, MissionError> {
    let Some(age) = age else {
        return select(state, subject, seed);
    };
    if !(4..=12).contains(&age) {
        return Err(MissionError::InvalidState);
    }
    let graph = CurriculumGraph::active().map_err(|_| MissionError::InvalidState)?;
    let starting_year = age.saturating_sub(5).min(6);
    // Keep both subjects in practice, independently of each other's placement.
    let latest_subject = graph
        .nodes()
        .filter_map(|n| {
            state
                .practice
                .get(&n.id)
                .filter(|p| p.last_completion > 0)
                .map(|p| (p.last_completion, n.subject.as_str()))
        })
        .max_by_key(|(sequence, _)| *sequence)
        .map(|(_, subject)| subject);
    let subject = subject.unwrap_or(if latest_subject == Some("maths") {
        "english"
    } else {
        "maths"
    });
    let target_year = effective_year(starting_year, subject, graph, state);
    let easy = |id: &str| {
        state.practice.get(id).is_some_and(|p| {
            let mut checks: Vec<_> = p.checks.values().collect();
            checks.sort_by_key(|c| std::cmp::Reverse(c.sequence));
            checks.len() >= 3 && checks.iter().take(3).all(|c| c.correct)
        })
    };
    fn review<'a>(
        node: &'a SkillNode,
        graph: &'a CurriculumGraph,
        state: &MissionState,
    ) -> &'a SkillNode {
        if let Some(p) = state.practice.get(&node.id).filter(|p| p.struggles >= 2) {
            let mut checked_prereq = false;
            for parent in node.prerequisites.iter().filter_map(|id| graph.get(id)) {
                checked_prereq = true;
                let successes = state.practice.get(&parent.id).map_or(0, |v| {
                    v.checks
                        .values()
                        .filter(|c| c.correct && c.sequence > p.review_after)
                        .count()
                });
                if successes < 2 {
                    return review(parent, graph, state);
                }
            }
            if !checked_prereq && skill_year(node) > 0 {
                let earlier_year = skill_year(node) - 1;
                if let Some(easier) = graph
                    .nodes()
                    .filter(|n| n.subject == node.subject && skill_year(n) == earlier_year)
                    .find(|n| {
                        state.practice.get(&n.id).map_or(0, |v| {
                            v.checks
                                .values()
                                .filter(|c| c.correct && c.sequence > p.review_after)
                                .count()
                        }) < 2
                    })
                {
                    return review(easier, graph, state);
                }
            }
        }
        node
    }
    // Most recent difficulty at or below the current adaptive year first;
    // recursively step back if the prerequisite is also too difficult.
    // Supported completions cannot clear this review.
    if let Some(node) = graph
        .nodes()
        .filter(|n| n.subject == subject && skill_year(n) <= target_year)
        .filter(|n| state.practice.get(&n.id).is_some_and(|p| p.struggles >= 2))
        .max_by_key(|n| state.practice[&n.id].review_after)
    {
        return Ok(Some(projection(review(node, graph, state), state)?));
    }
    let mut candidates: Vec<_> = graph
        .nodes()
        .filter(|n| {
            n.subject == subject
                && skill_year(n) >= target_year
                && !easy(&n.id)
                && n.prerequisites.iter().all(|id| {
                    graph
                        .get(id)
                        .is_some_and(|p| skill_year(p) < target_year || easy(id))
                })
        })
        .collect();
    if let Some(earliest) = candidates.iter().map(|n| skill_year(n)).min() {
        candidates.retain(|n| skill_year(n) == earliest);
    }
    // Continue a started skill rather than switching after every answer.
    if let Some(node) = candidates
        .iter()
        .filter(|n| state.practice.contains_key(&n.id))
        .max_by_key(|n| {
            state.practice[&n.id].last_completion.max(
                state.practice[&n.id]
                    .checks
                    .values()
                    .map(|c| c.sequence)
                    .max()
                    .unwrap_or(0),
            )
        })
    {
        return Ok(Some(projection(node, state)?));
    }
    if let Some(node) = candidates.first() {
        return Ok(Some(projection(node, state)?));
    }
    // At the end of the available graph, keep useful practice available.
    graph
        .nodes()
        .filter(|n| n.subject == subject)
        .max_by_key(|n| (skill_year(n), &n.id))
        .map(|n| projection(n, state))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wonderwilds_contracts::{LearningEvidenceSchemaVersion, SupportState};
    fn event(skill: &str, n: u64, correct: bool, supported: bool) -> MissionObservation {
        MissionObservation {
            activity_completed: correct || supported,
            parameter_fingerprint: format!("{skill}-item-{n}"),
            evidence: LearningEvidence {
                schema_version: LearningEvidenceSchemaVersion::V10,
                event_id: format!("e{n}"),
                encounter_id: format!("a{n}"),
                skill_id: skill.into(),
                variant_id: format!("v{n}"),
                item_family: "question".into(),
                context_id: "practice".into(),
                representation: "number_entry".into(),
                session_id: format!("session-{}", n % 2),
                server_sequence: n,
                provenance: Provenance::ServerVerified,
                event_kind: if supported {
                    EventKind::WorkedExample
                } else {
                    EventKind::AnswerCheck
                },
                result: if supported {
                    ResultKind::NotAssessed
                } else if correct {
                    ResultKind::Correct
                } else {
                    ResultKind::Incorrect
                },
                first_check: !supported,
                support: SupportState {
                    hint_count: 0,
                    worked_example: supported,
                    read_aloud: false,
                },
            },
        }
    }
    #[test]
    fn age_estimate_moves_practice_without_granting_mastery() {
        let mut state = MissionState::default();
        for age in 4..=12 {
            let chosen = select_for_age(&state, Some(age), Some("maths"), 1)
                .unwrap()
                .unwrap();
            let expected = age.saturating_sub(5).min(6);
            assert!(chosen.skill_id.starts_with(&format!(
                "M-{}-",
                if expected == 0 {
                    "K".into()
                } else {
                    expected.to_string()
                }
            )));
        }
        assert!(select_for_age(&state, Some(13), None, 1).is_err());
        assert_eq!(
            select_for_age(&state, None, None, 1),
            select(&state, None, 1)
        );
        let initial = select_for_age(&state, Some(8), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        for seq in 1..=3 {
            record(&mut state, &event(&initial, seq, true, false));
        }
        assert_ne!(
            select_for_age(&state, Some(8), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id,
            initial
        );
        assert!(!ready(&state.practice[&initial]));
        assert!(state.completed_skills.is_empty());
        let mut supported = MissionState::default();
        for seq in 1..=10 {
            record(&mut supported, &event(&initial, seq, true, true));
        }
        assert_eq!(
            select_for_age(&supported, Some(8), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id,
            initial
        );
    }

    #[test]
    fn age_overestimate_reviews_prerequisites_and_returns_after_independent_success() {
        let mut state = MissionState::default();
        let initial = select_for_age(&state, Some(9), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        let graph = CurriculumGraph::active().unwrap();
        assert!(!graph.get(&initial).unwrap().prerequisites.is_empty());
        for seq in 1..=2 {
            record(&mut state, &event(&initial, seq, false, false));
        }
        let mut hinted = event(&initial, 3, true, false);
        hinted.evidence.support.hint_count = 1;
        record(&mut state, &hinted);
        assert_eq!(
            state.practice[&initial].struggles, 2,
            "Hinted correctness cannot clear difficulty review"
        );
        let parent = select_for_age(&state, Some(9), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(graph.get(&initial).unwrap().prerequisites.contains(&parent));
        record(&mut state, &event(&parent, 3, true, true));
        assert_eq!(
            select_for_age(&state, Some(9), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id,
            parent
        );
        for seq in 4..=5 {
            record(&mut state, &event(&parent, seq, true, false));
        }
        // Review all prerequisites, never fabricate their mastery.
        let next = select_for_age(&state, Some(9), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert_ne!(next, parent);
        assert!(state.completed_skills.is_empty());
    }

    #[test]
    fn replacement_has_every_skill_and_ten_distinct_items() {
        let graph = CurriculumGraph::active().unwrap();
        assert_eq!(graph.nodes().count(), 736);
        assert_eq!(graph.topological_order().unwrap().len(), 736);
        for n in graph.nodes() {
            assert!(!n.learning_resources.is_empty());
            let fingerprints = (0..10)
                .map(|seed| {
                    practice_activity(&n.id, seed, "coverage")
                        .unwrap()
                        .canonical_fingerprint()
                        .to_owned()
                })
                .collect::<BTreeSet<_>>();
            assert_eq!(fingerprints.len(), 10, "{}", n.id);
        }
    }
    #[test]
    fn ten_items_unlock_children_and_supported_work_is_not_readiness() {
        let mut state = MissionState::default();
        for n in 1..=9 {
            super::super::record(&mut state, event("M-K-001", n, true, false)).unwrap();
        }
        assert!(!completed("M-K-001", &state));
        super::super::record(&mut state, event("M-K-001", 10, true, false)).unwrap();
        assert!(completed("M-K-001", &state));
        assert_eq!(summary("M-K-001", &state).status, Status::PracticeReady);
        let mut supported = MissionState::default();
        let mut history = Vec::new();
        for n in 1..=10 {
            let e = event("M-K-001", n, false, true);
            history.push(e.clone());
            super::super::record(&mut supported, e).unwrap();
        }
        assert!(completed("M-K-001", &supported));
        assert_eq!(summary("M-K-001", &supported).eligible_checks, 0);
        assert_ne!(summary("M-K-001", &supported).status, Status::PracticeReady);
        assert_eq!(replay(&history).unwrap(), supported);
    }
    #[test]
    fn every_replacement_skill_is_reachable_and_policy_storage_stays_bounded() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        let mut sequence = 0;
        for node in graph.topological_order().unwrap() {
            assert!(node.prerequisites.iter().all(|p| completed(p, &state)));
            for _ in 0..10 {
                sequence += 1;
                super::super::record(&mut state, event(&node.id, sequence, true, false)).unwrap();
            }
            assert!(completed(&node.id, &state));
        }
        assert!(select(&state, None, 0).unwrap().is_none());
        assert_eq!(state.practice.len(), 736);
        assert!(serde_json::to_vec(&state).unwrap().len() < 3 * 1024 * 1024);
        // Further review replaces a bounded check, never grows a lifetime history in the checkpoint.
        for n in 1..=100 {
            super::super::record(&mut state, event("M-K-001", sequence + n, true, false)).unwrap();
        }
        assert_eq!(state.practice["M-K-001"].checks.len(), 10);
        assert_eq!(state.practice["M-K-001"].explored.len(), 10);
    }

    #[test]
    fn repeated_difficulty_revisits_parent_then_returns_without_erasing_progress() {
        let mut state = MissionState::default();
        for n in 1..=10 {
            super::super::record(&mut state, event("M-K-001", n, true, false)).unwrap();
        }
        for n in 11..=12 {
            super::super::record(&mut state, event("M-K-003", n, false, false)).unwrap();
        }
        assert_eq!(
            select(&state, None, 0).unwrap().unwrap().skill_id,
            "M-K-001"
        );
        super::super::record(&mut state, event("M-K-001", 13, true, false)).unwrap();
        // M-K-003 also has another prerequisite; review all listed dependencies.
        let graph = CurriculumGraph::active().unwrap();
        for (i, id) in graph
            .get("M-K-003")
            .unwrap()
            .prerequisites
            .iter()
            .enumerate()
        {
            super::super::record(&mut state, event(id, 14 + i as u64, true, false)).unwrap();
        }
        assert_eq!(
            select(&state, None, 0).unwrap().unwrap().skill_id,
            "M-K-003"
        );
        assert!(completed("M-K-001", &state));
    }

    #[test]
    fn too_easy_progresses_to_higher_year_levels_without_fake_mastery() {
        let mut state = MissionState::default();
        let mut seq = 0;
        // Age 6 starts in Year 1. Six consecutive independent correct answers
        // should advance to Year 2, and six more to Year 3.
        let mut chosen = select_for_age(&state, Some(6), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(chosen.starts_with("M-1-"), "expected Year 1, got {chosen}");
        for _ in 0..6 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(6), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        assert!(chosen.starts_with("M-2-"), "expected Year 2, got {chosen}");
        for _ in 0..6 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(6), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        assert!(chosen.starts_with("M-3-"), "expected Year 3, got {chosen}");
        assert!(state.completed_skills.is_empty());
    }

    #[test]
    fn too_hard_steps_backwards_to_easier_years_and_recovers_upward() {
        let mut state = MissionState::default();
        let mut seq = 0;
        // Age 10 starts in Year 5. Consistent mistakes step back through
        // easier tasks and lower year levels.
        let mut chosen = select_for_age(&state, Some(10), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(chosen.starts_with("M-5-"), "expected Year 5, got {chosen}");
        for _ in 0..6 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, false, false));
            chosen = select_for_age(&state, Some(10), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        let lowered_year = chosen
            .split('-')
            .nth(1)
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);
        assert!(
            lowered_year <= 3,
            "expected stepping back to Year 3 or lower, got {chosen}"
        );
        // Once the learner consistently succeeds at the easier level,
        // progression moves back upward.
        for _ in 0..8 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(10), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        let recovered_year = chosen
            .split('-')
            .nth(1)
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);
        assert!(
            recovered_year > lowered_year,
            "expected upward recovery from Year {lowered_year}, got {chosen}"
        );
        assert!(state.completed_skills.is_empty());
    }

    #[test]
    fn maths_and_english_adapt_independently_for_all_ages() {
        let state = MissionState::default();
        for age in 4u8..=12 {
            let expected = age.saturating_sub(5).min(6);
            let tag = if expected == 0 {
                "K".to_owned()
            } else {
                expected.to_string()
            };
            let english = select_for_age(&state, Some(age), Some("english"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            assert!(
                english.starts_with(&format!("E-{tag}-")),
                "age {age} expected E-{tag}-, got {english}"
            );
        }

        // Advance maths while stepping back in english for an 8-year-old (Year 3).
        let mut mixed = MissionState::default();
        let mut seq = 0;
        for _ in 0..6 {
            let m = select_for_age(&mixed, Some(8), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seq += 1;
            record(&mut mixed, &event(&m, seq, true, false));
        }
        for _ in 0..3 {
            let e = select_for_age(&mixed, Some(8), Some("english"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seq += 1;
            record(&mut mixed, &event(&e, seq, false, false));
        }
        let next_maths = select_for_age(&mixed, Some(8), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        let next_english = select_for_age(&mixed, Some(8), Some("english"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(next_maths.starts_with("M-4-"), "got {next_maths}");
        let english_year = next_english
            .split('-')
            .nth(1)
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);
        assert!(english_year <= 2, "got {next_english}");
    }

    #[test]
    fn repeating_correct_item_never_creates_false_downward_streak() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        let start = select_for_age(&state, Some(9), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(start.starts_with("M-4-"), "got {start}");

        // Two wrong checks, then a correct check on item-c (breaks streak), then one wrong check.
        let obs = |item: &str, seq: u64, correct: bool| {
            let mut e = event(&start, seq, correct, false);
            e.parameter_fingerprint = item.into();
            e
        };
        record(&mut state, &obs("item-a", 1, false));
        record(&mut state, &obs("item-b", 2, false));
        record(&mut state, &obs("item-c", 3, true));
        record(&mut state, &obs("item-d", 4, false));
        // Repeating item-c correctly overwrites its sequence 3 -> 5; must NOT drop a year.
        record(&mut state, &obs("item-c", 5, true));

        assert_eq!(effective_year(4, "maths", graph, &state), 4);
    }

    #[test]
    fn other_subject_support_never_resets_streak() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        let maths_skill = select_for_age(&state, Some(8), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        let english_skill = select_for_age(&state, Some(8), Some("english"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert!(maths_skill.starts_with("M-3-"), "got {maths_skill}");

        for seq in 1..=3 {
            record(&mut state, &event(&maths_skill, seq, true, false));
        }
        // Supported English attempt consumes sequence 4 without recording an independent check.
        record(&mut state, &event(&english_skill, 4, true, true));
        for seq in 5..=7 {
            record(&mut state, &event(&maths_skill, seq, true, false));
        }

        // Six consecutive independent maths successes must still advance Year 3 -> Year 4.
        assert_eq!(effective_year(3, "maths", graph, &state), 4);
    }
}
