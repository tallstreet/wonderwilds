//! Draft NSW practice progression, independent of academic mastery and story access.
use super::*;

const INITIAL_REVIEW_INTERVAL: u64 = 16;
const MAX_REVIEW_INTERVAL: u64 = 128;
const YEAR_ADVANCE_STREAK: u8 = 12;
const YEAR_ADVANCE_MIN_SKILLS: usize = 3;
const YEAR_ADVANCE_MIN_STRANDS: usize = 2;
const YEAR_STEP_DOWN_STREAK: u8 = 3;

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
    /// Current spaced-retrieval interval in learning sequences (0 = not scheduled).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub review_interval: u64,
    /// Sequence at or after which a spaced retrieval check is due (0 = not scheduled).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_review_sequence: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    pub correct: bool,
    pub sequence: u64,
    pub session: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub representation: String,
}

fn recent_independent_successes(p: &Practice, required: usize) -> bool {
    if required == 0 {
        return false;
    }
    let mut checks: Vec<_> = p.checks.values().collect();
    checks.sort_by_key(|c| std::cmp::Reverse(c.sequence));
    checks.len() >= required && checks.iter().take(required).all(|c| c.correct)
}

/// Whether a skill has enough scheduling evidence to move forward within a year
/// without ever claiming PracticeReady or independent academic mastery.
fn progressed_for_age(id: &str, state: &MissionState) -> bool {
    let auto_count = exercises::automatic_item_count(id);
    state.practice.get(id).is_some_and(|p| {
        if auto_count == 0 {
            !p.explored.is_empty()
        } else {
            recent_independent_successes(p, auto_count.min(3))
        }
    })
}

pub fn review_due(p: &Practice, current_sequence: u64) -> bool {
    p.next_review_sequence > 0 && current_sequence >= p.next_review_sequence && p.struggles < 2
}

pub fn record(state: &mut MissionState, o: &MissionObservation) {
    let e = &o.evidence;
    if e.provenance != Provenance::ServerVerified {
        return;
    }
    let auto_count = exercises::automatic_item_count(&e.skill_id);
    let p = state.practice.entry(e.skill_id.clone()).or_default();
    if e.event_kind == EventKind::AnswerCheck && e.first_check {
        if e.result == ResultKind::Incorrect {
            p.struggles = p.struggles.saturating_add(1).min(2);
            if p.struggles == 2 {
                p.review_after = e.server_sequence;
            }
            if p.next_review_sequence > 0 {
                p.review_interval = INITIAL_REVIEW_INTERVAL;
                p.next_review_sequence = e.server_sequence.saturating_add(INITIAL_REVIEW_INTERVAL);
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
            p.checks.insert(
                o.parameter_fingerprint.clone(),
                Check {
                    correct: e.result == ResultKind::Correct,
                    sequence: e.server_sequence,
                    session: e.session_id.clone(),
                    context: e.context_id.clone(),
                    representation: e.representation.clone(),
                },
            );
            if p.checks.len() > 10 {
                let oldest = p
                    .checks
                    .iter()
                    .min_by_key(|(_, c)| c.sequence)
                    .unwrap()
                    .0
                    .clone();
                p.checks.remove(&oldest);
            }
            if e.result == ResultKind::Correct && auto_count > 0 {
                if p.next_review_sequence > 0 && e.server_sequence >= p.next_review_sequence {
                    let next_interval = p
                        .review_interval
                        .max(INITIAL_REVIEW_INTERVAL)
                        .saturating_mul(2)
                        .min(MAX_REVIEW_INTERVAL);
                    p.review_interval = next_interval;
                    p.next_review_sequence = e.server_sequence.saturating_add(next_interval);
                } else if p.next_review_sequence == 0
                    && recent_independent_successes(p, auto_count.min(3))
                {
                    p.review_interval = INITIAL_REVIEW_INTERVAL;
                    p.next_review_sequence =
                        e.server_sequence.saturating_add(INITIAL_REVIEW_INTERVAL);
                }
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

fn current_sequence(state: &MissionState) -> u64 {
    state.last_sequence.max(
        state
            .practice
            .values()
            .map(|p| {
                p.last_completion
                    .max(p.checks.values().map(|c| c.sequence).max().unwrap_or(0))
            })
            .max()
            .unwrap_or(0),
    )
}

pub fn summary(skill: &str, state: &MissionState) -> SkillSummary {
    let p = state.practice.get(skill).cloned().unwrap_or_default();
    let ready = ready(&p);
    let distinct_contexts = p
        .checks
        .values()
        .filter(|c| !c.context.is_empty())
        .map(|c| c.context.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let distinct_representations = p
        .checks
        .values()
        .filter(|c| !c.representation.is_empty())
        .map(|c| c.representation.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let distinct_sessions = p
        .checks
        .values()
        .filter(|c| !c.session.is_empty())
        .map(|c| c.session.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let is_review_due = review_due(&p, current_sequence(state));
    SkillSummary {
        skill_id: skill.into(),
        status: if ready {
            Status::PracticeReady
        } else if !p.checks.is_empty() || !p.explored.is_empty() {
            Status::Practising
        } else {
            Status::Unseen
        },
        eligible_checks: p.checks.len(),
        correct_checks: p.checks.values().filter(|c| c.correct).count(),
        distinct_variants: p.checks.len(),
        distinct_contexts: if !p.checks.is_empty() && distinct_contexts == 0 {
            1
        } else {
            distinct_contexts
        },
        distinct_representations: if !p.checks.is_empty() && distinct_representations == 0 {
            1
        } else {
            distinct_representations
        },
        distinct_sessions,
        blockers: vec![
            "Draft practice evidence; educator calibration and mastery review remain pending."
                .into(),
        ],
        next_step: if p.struggles >= 2 {
            "Revisit a prerequisite, then return to this skill."
        } else if is_review_due {
            "Spaced review due: try a fresh retrieval check to keep this skill sharp."
        } else if ready {
            "Ready for related practice after ten distinct checks; this is not certified mastery."
        } else if p.explored.len() >= 10 {
            "Explored ten items, including support. Related practice is available; ability is not established by support."
        } else {
            "Try ten different items. Help and supported exploration remain available."
        }
        .into(),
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
            let child_auto = exercises::automatic_item_count(&n.id);
            subject.is_none_or(|s| s == n.subject)
                && !completed(&n.id, state)
                && n.prerequisites.iter().all(|p| {
                    completed(p, state)
                        || (child_auto > 0 && exercises::automatic_item_count(p) == 0)
                })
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
                .filter(|n| exercises::automatic_item_count(&n.id) > 0)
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
    if candidates
        .iter()
        .any(|s| exercises::automatic_item_count(&s.skill_id) > 0)
    {
        candidates.retain(|s| exercises::automatic_item_count(&s.skill_id) > 0);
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

fn strand_priority(subject: &str, strand: &str) -> u8 {
    match (subject, strand) {
        ("maths", "Number and algebra") => 0,
        ("maths", "Measurement and space") => 1,
        ("maths", "Statistics and probability") => 2,
        ("english", "Foundational literacy") => 0,
        ("english", "Understanding texts") => 1,
        ("english", "Creating texts") => 2,
        ("english", "Oral language") => 3,
        _ => 4,
    }
}

fn pick_balanced_candidate<'a>(
    candidates: &[&'a SkillNode],
    subject: &str,
    year: u8,
    graph: &CurriculumGraph,
    state: &MissionState,
) -> Option<&'a SkillNode> {
    let mut strand_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut strand_last_seq: BTreeMap<&str, u64> = BTreeMap::new();
    for node in graph.nodes().filter(|n| n.subject == subject) {
        if let Some(p) = state.practice.get(&node.id) {
            let seq = p
                .last_completion
                .max(p.checks.values().map(|c| c.sequence).max().unwrap_or(0));
            let entry = strand_last_seq.entry(node.strand.as_str()).or_insert(0);
            if seq > *entry {
                *entry = seq;
            }
            if skill_year(node) == year {
                let items = p.checks.len().max(p.explored.len());
                *strand_counts.entry(node.strand.as_str()).or_insert(0) += items;
            }
        }
    }
    candidates.iter().copied().min_by_key(|n| {
        let count = strand_counts.get(n.strand.as_str()).copied().unwrap_or(0);
        let last_seq = strand_last_seq.get(n.strand.as_str()).copied().unwrap_or(0);
        (
            count,
            last_seq,
            strand_priority(subject, &n.strand),
            n.id.as_str(),
        )
    })
}

/// Derive an adaptive per-subject year level from the age-based starting year
/// and chronological independent first-check history. Consistently correct
/// answers across multiple skills and strands advance to higher years;
/// consistent mistakes step down to easier years. Purely deterministic and
/// never fabricates mastery.
fn effective_year(
    starting_year: u8,
    subject: &str,
    graph: &CurriculumGraph,
    state: &MissionState,
) -> u8 {
    let mut history: Vec<(u64, u8, &str, &str, bool)> = graph
        .nodes()
        .filter(|n| n.subject == subject)
        .filter_map(|n| {
            let y = skill_year(n);
            let id = n.id.as_str();
            let strand = n.strand.as_str();
            state.practice.get(&n.id).map(|p| {
                p.checks
                    .values()
                    .map(move |c| (c.sequence, y, id, strand, c.correct))
            })
        })
        .flatten()
        .collect();
    history.sort_by_key(|(sequence, _, _, _, _)| *sequence);

    let mut level = starting_year;
    let mut correct_streak: u8 = 0;
    let mut wrong_streak: u8 = 0;
    let mut streak_skills: BTreeSet<&str> = BTreeSet::new();
    let mut streak_strands: BTreeSet<&str> = BTreeSet::new();
    for (_, item_year, skill_id, strand, correct) in history {
        if correct {
            wrong_streak = 0;
            if item_year >= level {
                correct_streak = correct_streak.saturating_add(1);
                streak_skills.insert(skill_id);
                streak_strands.insert(strand);
                let available_strands = graph
                    .nodes()
                    .filter(|n| {
                        n.subject == subject
                            && skill_year(n) == level
                            && exercises::automatic_item_count(&n.id) > 0
                    })
                    .map(|n| n.strand.as_str())
                    .collect::<BTreeSet<_>>()
                    .len();
                let required_strands = YEAR_ADVANCE_MIN_STRANDS.min(available_strands.max(1));
                if correct_streak >= YEAR_ADVANCE_STREAK
                    && streak_skills.len() >= YEAR_ADVANCE_MIN_SKILLS
                    && streak_strands.len() >= required_strands
                {
                    level = (level + 1).min(6);
                    correct_streak = 0;
                    streak_skills.clear();
                    streak_strands.clear();
                }
            }
        } else {
            correct_streak = 0;
            streak_skills.clear();
            streak_strands.clear();
            if item_year <= level {
                wrong_streak = wrong_streak.saturating_add(1);
                if wrong_streak >= YEAR_STEP_DOWN_STREAK {
                    level = level.saturating_sub(1);
                    wrong_streak = 0;
                }
            }
        }
    }
    level
}

/// Age places practice in a draft school-year band; it never completes prerequisites.
/// Three distinct independent successes move scheduling forward within a year
/// (and explored workshop-only nodes never trap or block automatic skills),
/// twelve consecutive independent successes across multiple skills and strands
/// advance to a higher year level, spaced retrieval checks interleave when due,
/// and repeated mistakes step backwards to prerequisites and lower year levels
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
    fn review<'a>(
        node: &'a SkillNode,
        graph: &'a CurriculumGraph,
        state: &MissionState,
    ) -> &'a SkillNode {
        if let Some(p) = state.practice.get(&node.id).filter(|p| p.struggles >= 2) {
            let mut checked_prereq = false;
            for parent in node
                .prerequisites
                .iter()
                .filter_map(|id| graph.get(id))
                .filter(|n| exercises::automatic_item_count(&n.id) > 0)
            {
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
                    .filter(|n| {
                        n.subject == node.subject
                            && skill_year(n) == earlier_year
                            && exercises::automatic_item_count(&n.id) > 0
                    })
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
            let child_auto = exercises::automatic_item_count(&n.id);
            n.subject == subject
                && skill_year(n) >= target_year
                && !progressed_for_age(&n.id, state)
                && n.prerequisites.iter().all(|id| {
                    graph.get(id).is_some_and(|p| {
                        skill_year(p) < target_year
                            || progressed_for_age(id, state)
                            || (child_auto > 0 && exercises::automatic_item_count(id) == 0)
                    })
                })
        })
        .collect();
    let earliest = candidates.iter().map(|n| skill_year(n)).min();
    if let Some(earliest) = earliest {
        candidates.retain(|n| skill_year(n) == earliest);
    }
    if candidates
        .iter()
        .any(|n| exercises::automatic_item_count(&n.id) > 0)
    {
        candidates.retain(|n| exercises::automatic_item_count(&n.id) > 0);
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
    // Interleave a due spaced-retrieval check between skills without chaining reviews back-to-back.
    let now = current_sequence(state);
    let latest_subject_check_was_review = graph
        .nodes()
        .filter(|n| n.subject == subject)
        .filter_map(|n| {
            let p = state.practice.get(&n.id)?;
            let max_seq = p.checks.values().map(|c| c.sequence).max()?;
            let was_review = p.review_interval > INITIAL_REVIEW_INTERVAL
                && p.next_review_sequence == max_seq.saturating_add(p.review_interval);
            Some((max_seq, was_review))
        })
        .max_by_key(|(seq, _)| *seq)
        .is_some_and(|(_, was_review)| was_review);
    if !latest_subject_check_was_review
        && let Some(due) = graph
            .nodes()
            .filter(|n| {
                n.subject == subject
                    && skill_year(n) <= target_year
                    && exercises::automatic_item_count(&n.id) > 0
            })
            .filter(|n| {
                state
                    .practice
                    .get(&n.id)
                    .is_some_and(|p| review_due(p, now))
            })
            .min_by_key(|n| (state.practice[&n.id].next_review_sequence, n.id.as_str()))
    {
        return Ok(Some(projection(due, state)?));
    }
    if let Some(earliest) = earliest
        && let Some(node) = pick_balanced_candidate(&candidates, subject, earliest, graph, state)
    {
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
        // Age 6 starts in Year 1. Six consecutive answers must not prematurely
        // jump a whole year; twelve consecutive answers spanning >= 3 skills
        // and >= 2 strands advance Year 1 -> Year 2, and another twelve
        // (excluding interleaved due reviews) advance Year 2 -> Year 3.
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
        assert!(
            chosen.starts_with("M-1-"),
            "6 correct answers should stay in Year 1, got {chosen}"
        );
        for _ in 0..6 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(6), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        assert!(chosen.starts_with("M-2-"), "expected Year 2, got {chosen}");
        let mut y2_checks = 0;
        while y2_checks < 12 {
            seq += 1;
            if chosen.starts_with("M-2-") {
                y2_checks += 1;
            }
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(6), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        // If a due review is interleaved right at the Year 2 -> Year 3 boundary,
        // effective_year has still advanced to Year 3.
        let graph = CurriculumGraph::active().unwrap();
        assert_eq!(effective_year(1, "maths", graph, &state), 3);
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
        // Once the learner consistently succeeds across skills and strands
        // at the easier level, progression moves back upward.
        for _ in 0..16 {
            seq += 1;
            record(&mut state, &event(&chosen, seq, true, false));
            chosen = select_for_age(&state, Some(10), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
        }
        let graph = CurriculumGraph::active().unwrap();
        let recovered_year = effective_year(5, "maths", graph, &state);
        assert!(
            recovered_year > lowered_year,
            "expected upward recovery from Year {lowered_year}, got Year {recovered_year} ({chosen})"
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
            assert!(
                exercises::automatic_item_count(&english) > 0,
                "age {age} English starting skill {english} must be automatically assessable"
            );
        }

        // Advance maths while stepping back in english for an 8-year-old (Year 3).
        let mut mixed = MissionState::default();
        let mut seq = 0;
        for _ in 0..12 {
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
    fn other_subject_support_never_resets_streak() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        let english_skill = select_for_age(&state, Some(8), Some("english"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        let mut seq = 0;
        for _ in 0..6 {
            let m = select_for_age(&state, Some(8), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            assert!(m.starts_with("M-3-"), "got {m}");
            seq += 1;
            record(&mut state, &event(&m, seq, true, false));
        }
        // Supported English attempt consumes a sequence without recording an independent check.
        seq += 1;
        record(&mut state, &event(&english_skill, seq, true, true));
        for _ in 0..6 {
            let m = select_for_age(&state, Some(8), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seq += 1;
            record(&mut state, &event(&m, seq, true, false));
        }

        // Twelve consecutive independent maths successes across strands must advance Year 3 -> Year 4.
        assert_eq!(effective_year(3, "maths", graph, &state), 4);
    }

    #[test]
    fn kindergarten_english_and_zero_auto_prerequisites_never_trap_learners() {
        let mut state = MissionState::default();
        // Ages 4 and 5 in English must start on an automatically assessable skill, not E-K-OLC-001.
        for age in [4u8, 5u8] {
            let chosen = select_for_age(&state, Some(age), Some("english"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            assert!(chosen.starts_with("E-K-"), "got {chosen}");
            assert!(
                exercises::automatic_item_count(&chosen) >= 3,
                "expected automatic Kindergarten English skill, got {chosen}"
            );
        }
        // Exploring a workshop-only skill progresses scheduling without claiming PracticeReady.
        let graph = CurriculumGraph::active().unwrap();
        let workshop_skill = graph
            .nodes()
            .find(|n| exercises::automatic_item_count(&n.id) == 0)
            .expect("graph has at least one workshop-only skill")
            .id
            .clone();
        record(&mut state, &event(&workshop_skill, 1, false, true));
        assert!(progressed_for_age(&workshop_skill, &state));
        let ws_summary = summary(&workshop_skill, &state);
        assert_eq!(ws_summary.status, Status::Practising);
        assert_eq!(ws_summary.eligible_checks, 0);

        // Zero-auto prerequisites must not hard-block downstream automatic skills in frontier.
        let unblocked = graph
            .nodes()
            .find(|n| {
                exercises::automatic_item_count(&n.id) > 0
                    && !n.prerequisites.is_empty()
                    && n.prerequisites
                        .iter()
                        .all(|p| exercises::automatic_item_count(p) == 0)
            })
            .expect("graph has at least one automatic skill with zero-auto prerequisites");
        let subject_frontier =
            frontier(&MissionState::default(), Some(&unblocked.subject)).unwrap();
        assert!(
            subject_frontier.iter().any(|s| s.skill_id == unblocked.id),
            "{} should not be hard-blocked by zero-auto prerequisites {:?}",
            unblocked.id,
            unblocked.prerequisites
        );
    }

    #[test]
    fn candidate_selection_rotates_across_strands_instead_of_linear_id_order() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        let mut seq = 0;
        let mut seen_maths_strands = Vec::new();
        for _ in 0..3 {
            let skill = select_for_age(&state, Some(5), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seen_maths_strands.push(graph.get(&skill).unwrap().strand.clone());
            for _ in 0..3 {
                seq += 1;
                record(&mut state, &event(&skill, seq, true, false));
            }
        }
        assert_eq!(
            seen_maths_strands,
            vec![
                "Number and algebra",
                "Measurement and space",
                "Statistics and probability",
            ]
        );

        let mut eng_state = MissionState::default();
        let mut eng_seq = 0;
        let mut seen_eng_strands = Vec::new();
        for _ in 0..3 {
            let skill = select_for_age(&eng_state, Some(5), Some("english"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seen_eng_strands.push(graph.get(&skill).unwrap().strand.clone());
            for _ in 0..3 {
                eng_seq += 1;
                record(&mut eng_state, &event(&skill, eng_seq, true, false));
            }
        }
        assert_eq!(
            seen_eng_strands,
            vec![
                "Foundational literacy",
                "Understanding texts",
                "Oral language",
            ]
        );

        let mut y1_eng_state = MissionState::default();
        let mut y1_eng_seq = 0;
        let mut seen_y1_eng_strands = Vec::new();
        for _ in 0..3 {
            let skill = select_for_age(&y1_eng_state, Some(6), Some("english"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seen_y1_eng_strands.push(graph.get(&skill).unwrap().strand.clone());
            for _ in 0..3 {
                y1_eng_seq += 1;
                record(&mut y1_eng_state, &event(&skill, y1_eng_seq, true, false));
            }
        }
        assert_eq!(
            seen_y1_eng_strands,
            vec![
                "Foundational literacy",
                "Understanding texts",
                "Creating texts",
            ]
        );
    }

    #[test]
    fn single_skill_streak_does_not_jump_a_school_year() {
        let graph = CurriculumGraph::active().unwrap();
        let mut state = MissionState::default();
        // Even 10 consecutive correct answers on a single skill/strand cannot jump a year.
        for seq in 1..=10 {
            record(&mut state, &event("M-K-001", seq, true, false));
        }
        assert_eq!(effective_year(0, "maths", graph, &state), 0);
    }

    #[test]
    fn summary_reports_real_contexts_representations_and_sessions() {
        let mut state = MissionState::default();
        let mut e1 = event("M-K-001", 1, true, false);
        e1.evidence.context_id = "pips_bridge:bridge_bank".into();
        e1.evidence.representation = "dots".into();
        e1.evidence.session_id = "sess-a".into();
        let mut e2 = event("M-K-001", 2, true, false);
        e2.evidence.context_id = "pips_picnic:workshop".into();
        e2.evidence.representation = "ten_frame".into();
        e2.evidence.session_id = "sess-b".into();
        let mut e3 = event("M-K-001", 3, true, false);
        e3.evidence.context_id = "pips_picnic:workshop".into();
        e3.evidence.representation = "number_entry".into();
        e3.evidence.session_id = "sess-a".into();
        record(&mut state, &e1);
        record(&mut state, &e2);
        record(&mut state, &e3);
        let s = summary("M-K-001", &state);
        assert_eq!(s.eligible_checks, 3);
        assert_eq!(s.distinct_contexts, 2);
        assert_eq!(s.distinct_representations, 3);
        assert_eq!(s.distinct_sessions, 2);
    }

    #[test]
    fn spaced_retrieval_schedules_due_reviews_without_revoking_progress() {
        let mut state = MissionState::default();
        let mut seq = 0;
        let first_skill = select_for_age(&state, Some(5), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        for _ in 0..3 {
            seq += 1;
            record(&mut state, &event(&first_skill, seq, true, false));
        }
        assert_eq!(
            state.practice[&first_skill].review_interval,
            INITIAL_REVIEW_INTERVAL
        );
        assert_eq!(
            state.practice[&first_skill].next_review_sequence,
            seq + INITIAL_REVIEW_INTERVAL
        );
        // Complete 6 more skills (18 checks) so no skill is mid-flight and first_skill is due.
        for _ in 0..18 {
            let next = select_for_age(&state, Some(5), Some("maths"), 1)
                .unwrap()
                .unwrap()
                .skill_id;
            seq += 1;
            record(&mut state, &event(&next, seq, true, false));
        }
        assert!(review_due(&state.practice[&first_skill], seq));
        assert!(
            summary(&first_skill, &state)
                .next_step
                .contains("Spaced review due")
        );
        let scheduled = select_for_age(&state, Some(5), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert_eq!(scheduled, first_skill);
        // Answering the due review expands the interval and returns to new learning.
        seq += 1;
        record(&mut state, &event(&first_skill, seq, true, false));
        assert_eq!(
            state.practice[&first_skill].review_interval,
            INITIAL_REVIEW_INTERVAL * 2
        );
        assert!(!review_due(&state.practice[&first_skill], seq));
        let after_review = select_for_age(&state, Some(5), Some("maths"), 1)
            .unwrap()
            .unwrap()
            .skill_id;
        assert_ne!(after_review, first_skill);
    }
}
