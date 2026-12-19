use super::*;
use crate::{
    game::Identity,
    identity::postgres::{PostgresIdentity, VerifiedContext},
    story::repository::{PostgresRepository as StoryRepository, Repository as StoryApi},
};
use serde_json::{Value, json};

fn command(id: &str, revision: u64, payload: Value) -> Value {
    json!({"schemaVersion":"1.0","commandId":id,"expectedRevision":revision,"payload":payload})
}

fn story_action(snapshot: &Value, kind: &str, destination: Option<&str>) -> Value {
    let action = snapshot["sceneInput"]["availableActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|candidate| {
            candidate["action"]["type"] == kind
                && destination.is_none_or(|value| candidate["action"]["destinationId"] == value)
        })
        .unwrap_or_else(|| {
            panic!(
                "missing story action {kind} to {destination:?}: {}",
                snapshot["sceneInput"]["availableActions"]
            )
        });
    command(
        &format!("story-{}-{}", snapshot["revision"], kind),
        snapshot["revision"].as_u64().unwrap(),
        json!({"type":"choose","actionId":action["id"]}),
    )
}

fn travel(story: &StoryRepository, identity: &Identity, destination: &str) -> Value {
    let snapshot = story.read(identity).unwrap();
    if snapshot["locationId"] == destination {
        return snapshot;
    }
    let request = story_action(&snapshot, "travel", Some(destination));
    story.execute(identity, &request).unwrap()
}

fn answer_for(activity: &Value) -> Value {
    let task = &activity["task"];
    match task["kind"].as_str().unwrap() {
        "question" => current_answer_for(activity),
        "pairing" => {
            let objects = task["objects"].as_array().unwrap();
            let recipients = task["recipients"].as_array().unwrap();
            assert_eq!(objects.len(), recipients.len());
            json!({
                "kind":"pairing",
                "assignments":objects.iter().zip(recipients).map(|(object,recipient)|json!({"objectId":object["id"],"recipientId":recipient["id"]})).collect::<Vec<_>>()
            })
        }
        "count_collection" => {
            let count = task["objects"].as_array().unwrap().len() as i64;
            let choice = task["choices"]
                .as_array()
                .unwrap()
                .iter()
                .find(|choice| choice["value"] == count)
                .unwrap();
            json!({"kind":"choice","choiceId":choice["id"]})
        }
        "compare_collections" => {
            let groups = task["collections"].as_array().unwrap();
            let mode = task["promptMode"].as_str().unwrap();
            let target = groups
                .iter()
                .min_by_key(|group| {
                    let count = group["items"].as_array().unwrap().len();
                    if mode == "fewer" {
                        count
                    } else {
                        usize::MAX - count
                    }
                })
                .unwrap();
            json!({"kind":"choice","choiceId":target["id"]})
        }
        "number_path" => {
            let shown = task["shown"].as_array().unwrap();
            let last = shown.last().unwrap().as_i64().unwrap();
            let delta = if task["direction"] == "forward" {
                1
            } else {
                -1
            };
            let value = last + delta;
            let choice = task["choices"]
                .as_array()
                .unwrap()
                .iter()
                .find(|choice| choice["value"] == value)
                .unwrap();
            json!({"kind":"choice","choiceId":choice["id"]})
        }
        "part_whole" => {
            let value = task["whole"].as_i64().unwrap() - task["shownPart"].as_i64().unwrap();
            let choice = task["choices"]
                .as_array()
                .unwrap()
                .iter()
                .find(|choice| choice["value"] == value)
                .unwrap();
            json!({"kind":"choice","choiceId":choice["id"]})
        }
        kind => panic!("unknown mission task kind {kind}"),
    }
}

fn wrong_answer_for(activity: &Value) -> Value {
    let mut answer = answer_for(activity);
    if answer["kind"] == "numbers" {
        answer["values"][0]["value"] = json!("999999");
    } else if answer["kind"] == "choice" {
        answer["choiceId"] = activity["task"]["interaction"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] != answer["choiceId"])
            .unwrap()["id"]
            .clone();
    } else {
        panic!("unexpected wrong-answer fixture");
    }
    answer
}

fn current_answer_for(activity: &Value) -> Value {
    let bank: Value = serde_json::from_str(include_str!(
        "../../../../../../content/curriculum/nsw/exercises-v1.json"
    ))
    .unwrap();
    let skill = bank["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["skillId"] == activity["skillId"])
        .unwrap();
    let exercise = skill["exercises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == activity["task"]["exerciseId"])
        .unwrap();
    let seed = activity["variantId"]
        .as_str()
        .unwrap()
        .rsplit('-')
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let item = &exercise["items"][(seed / skill["exercises"].as_array().unwrap().len())
        % exercise["items"].as_array().unwrap().len()];
    let mut answer = item["answer"].clone();
    for key in [
        "sourceScoring",
        "sourceInput",
        "acceptedSequences",
        "acceptedMappings",
    ] {
        if let Some(a) = answer.as_object_mut() {
            a.remove(key);
        }
    }
    let interaction = &activity["task"]["interaction"];
    if answer["rule"] == "equal" {
        let targets = interaction["targets"].as_array().unwrap();
        return json!({"kind":"assign","assignments":interaction["items"].as_array().unwrap().iter().enumerate().map(|(i,o)|json!({"objectId":o["id"],"targetId":targets[i%targets.len()]["id"]})).collect::<Vec<_>>()});
    }
    if answer["kind"] == "order" {
        let mut used = std::collections::BTreeSet::new();
        answer["itemIds"] = json!(
            answer["itemIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| {
                    let label = &item["interaction"]["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|i| i["id"] == *id)
                        .unwrap()["label"];
                    let matched = interaction["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|i| i["label"] == *label && !used.contains(i["id"].as_str().unwrap()))
                        .unwrap()["id"]
                        .as_str()
                        .unwrap()
                        .to_owned();
                    used.insert(matched.clone());
                    matched
                })
                .collect::<Vec<_>>()
        );
    }
    let remap = |id: &Value| {
        let label = &item["interaction"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == *id)
            .unwrap()["label"];
        interaction["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["label"] == *label)
            .unwrap()["id"]
            .clone()
    };
    if answer["kind"] == "choice" {
        answer["choiceId"] = remap(&answer["choiceId"]);
    }
    if answer["kind"] == "choices" {
        answer["choiceIds"] = json!(
            answer["choiceIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(remap)
                .collect::<Vec<_>>()
        );
    }
    answer
}

fn begin(
    repo: &PostgresRepository,
    identity: &Identity,
    snapshot: &Value,
    id: &str,
) -> (Value, Value) {
    let request = command(
        id,
        snapshot["revision"].as_u64().unwrap(),
        json!({"type":"begin"}),
    );
    let response = repo.execute(identity, &request).unwrap_or_else(|error| {
        panic!(
            "begin {id}: {error:?}; frontier={}",
            snapshot["frontierSkillId"]
        )
    });
    (request, response)
}

fn submit(
    repo: &PostgresRepository,
    identity: &Identity,
    snapshot: &Value,
    id: &str,
    answer: Value,
) -> Value {
    let active = &snapshot["activeActivity"];
    let request = command(
        id,
        snapshot["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":active["id"],"answer":answer}),
    );
    repo.execute(identity, &request).unwrap_or_else(|error| {
        panic!("mission submit {id} failed: {error:?}; request={request}; active={active}")
    })
}

fn row_count(client: &mut Client, table: &str, profile: &str) -> i64 {
    client
        .query_one(
            &format!("SELECT count(*) FROM wonderwilds.{table} WHERE profile_id::text=$1"),
            &[&profile],
        )
        .unwrap()
        .get(0)
}

#[test]
fn all_authored_mission_activities_match_closed_wire_contracts_without_answer_keys() {
    for skill in ["M01", "M03", "M04", "M05", "M06"] {
        let mut fingerprints = std::collections::BTreeSet::new();
        for seed in 0..12 {
            let activity = mission::authored_activity(skill, seed, "schema-check").unwrap();
            fingerprints.insert(activity.canonical_fingerprint().to_owned());
            let mut value = serde_json::to_value(&activity.view).unwrap();
            value["support"] = json!({"hintCount":0,"workedExample":false,"readAloud":false});
            validate("MissionActivity", &value)
                .unwrap_or_else(|error| panic!("{skill}/{seed}: {error:?}"));
            assert!(!value.to_string().contains("answerKey"));
            let themed = mission::discovery_activity(activity.clone());
            validate("MissionLearningFeedback", &json!({"result":"assisted","message":themed.discovery_solution(),"completed":true})).unwrap();
            validate("MissionLearningAnswer", &answer_for(&value)).unwrap();
        }
        assert!(
            fingerprints.len() >= 8,
            "{skill} has only {} canonical task shapes",
            fingerprints.len()
        );
    }
}

#[test]
#[ignore = "requires a fresh migrated PostgreSQL cluster in WW_MISSION_LEARNING_TEST_DATABASE_URL or WW_STORY_TEST_DATABASE_URL"]
fn postgres_mission_learning_atomicity_retry_ownership_export_and_delete() {
    let connection = std::env::var("WW_MISSION_LEARNING_TEST_DATABASE_URL")
        .or_else(|_| std::env::var("WW_STORY_TEST_DATABASE_URL"))
        .expect("dedicated synthetic mission-learning database required");
    let mut admin = Client::connect(&connection, NoTls).unwrap();
    admin.batch_execute("CREATE ROLE ww_mission_test LOGIN NOSUPERUSER NOBYPASSRLS; GRANT USAGE ON SCHEMA wonderwilds TO ww_mission_test; GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA wonderwilds TO ww_mission_test; GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA wonderwilds TO ww_mission_test;").unwrap();
    let parent = "71000000-0000-0000-0000-000000000001";
    let other_parent = "71000000-0000-0000-0000-000000000002";
    let profile = "72000000-0000-0000-0000-000000000001";
    let other_profile = "72000000-0000-0000-0000-000000000002";
    for (parent_id, profile_id, subject) in [
        (parent, profile, "primary"),
        (other_parent, other_profile, "other"),
    ] {
        admin.execute("INSERT INTO wonderwilds.parents(id,identity_issuer,identity_subject) VALUES($1::text::uuid,'synthetic-mission-test',$2)", &[&parent_id,&subject]).unwrap();
        admin.execute("INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES($1::text::uuid,$2::text::uuid,'beginning')", &[&profile_id,&parent_id]).unwrap();
    }
    let mut config: postgres::Config = connection.parse().unwrap();
    config.user("ww_mission_test");
    let host = match config.get_hosts().first().unwrap() {
        postgres::config::Host::Unix(path) => path.to_str().unwrap(),
        _ => panic!("private Unix socket required for disposable database tests"),
    };
    let restricted = format!(
        "host={host} port={} user=ww_mission_test dbname={}",
        config.get_ports()[0],
        config.get_dbname().unwrap()
    );
    let repo = PostgresRepository::new(restricted.clone());
    let story = StoryRepository::new(restricted.clone());
    assert_eq!(repo.readiness(), Ok(()));
    let identity_a = Identity {
        parent_id: parent.into(),
        profile_id: profile.into(),
        session_id: "synthetic-mission-session-a".into(),
    };
    let identity_b = Identity {
        session_id: "synthetic-mission-session-b".into(),
        ..identity_a.clone()
    };
    let foreign = Identity {
        parent_id: other_parent.into(),
        profile_id: profile.into(),
        session_id: "synthetic-mission-other".into(),
    };

    let story_initial = story.read(&identity_a).unwrap();
    let accept = story_action(&story_initial, "accept_mission", None);
    let story_active = story.execute(&identity_a, &accept).unwrap();
    assert_eq!(story_active["locationId"], "bridge_bank");
    let initial = repo.read(&identity_a).unwrap();
    assert_eq!(initial["revision"], 0);
    assert_eq!(initial["available"], true);
    assert!(initial["invitation"]["title"].as_str().is_some());
    assert_eq!(
        row_count(&mut admin, "mission_learning_progress", profile),
        0
    );
    assert_eq!(row_count(&mut admin, "progress", profile), 0);

    // First activity uses three real props, rather than a single marker. It is introduced, gets support only after commit,
    // then a correct supported answer completes it without independent credit.
    let (begin_request, begun) = begin(&repo, &identity_a, &initial, "begin-supported");
    let activity = begun["activeActivity"].clone();
    assert!(activity["revealedSupport"].is_null());
    let support = command(
        "support-first",
        1,
        json!({"type":"support","encounterId":activity["id"],"kind":"hint"}),
    );
    let supported = repo.execute(&identity_a, &support).unwrap();
    assert_eq!(
        supported["activeActivity"]["revealedSupport"]["kind"],
        "hint"
    );
    let supported_answer = command(
        "supported-answer",
        1, // Another tab added the hint after this answer was prepared.
        json!({"type":"answer","encounterId":activity["id"],"variantId":activity["variantId"],"answer":answer_for(&activity)}),
    );
    let completed = repo.execute(&identity_a, &supported_answer).unwrap();
    assert_eq!(completed["lastFeedback"]["result"], "correct");
    assert_eq!(completed["activeActivity"], Value::Null);
    let event_count_before_retry = row_count(&mut admin, "mission_learning_events", profile);
    assert_eq!(repo.execute(&identity_a, &begin_request).unwrap(), begun);
    assert_eq!(
        row_count(&mut admin, "mission_learning_events", profile),
        event_count_before_retry
    );
    let mut changed = begin_request.clone();
    changed["payload"] = json!({"type":"abandon","encounterId":"different"});
    assert_eq!(
        repo.execute(&identity_a, &changed),
        Err(Error::RevisionConflict)
    );

    // A wrong quantity issues a new question of the same skill, then support and
    // a correct answer complete it. Only the original first check is independent.
    let (_, second_begun) = begin(&repo, &identity_a, &completed, "begin-wrong");
    let second_activity = second_begun["activeActivity"].clone();
    assert_eq!(
        second_activity["skillId"], "M-K-001",
        "one item must not finish a skill"
    );
    let wrong = wrong_answer_for(&second_activity);
    let incorrect_request = command(
        "wrong-first",
        second_begun["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":second_activity["id"],"answer":wrong}),
    );
    let incorrect = repo.execute(&identity_a, &incorrect_request).unwrap();
    assert_eq!(incorrect["lastFeedback"]["result"], "incorrect");
    assert_eq!(incorrect["activeActivity"]["id"], second_activity["id"]);
    assert_eq!(incorrect["activeActivity"]["skillId"], "M-K-001");
    assert_ne!(
        incorrect["activeActivity"]["variantId"],
        second_activity["variantId"]
    );
    assert_ne!(incorrect["activeActivity"]["task"], second_activity["task"]);
    assert_eq!(
        repo.execute(&identity_a, &incorrect_request).unwrap(),
        incorrect
    );
    assert_eq!(
        repo.read(&identity_a).unwrap()["activeActivity"],
        incorrect["activeActivity"]
    );
    // Another tab still displays the old question. Its wrong answer must be
    // checked against that question, then receive a different variation.
    let old_wrong = command(
        "old-variant-wrong",
        second_begun["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":second_activity["id"],"variantId":second_activity["variantId"],"answer":wrong}),
    );
    let incorrect = repo.execute(&identity_a, &old_wrong).unwrap();
    assert_eq!(incorrect["lastFeedback"]["result"], "incorrect");
    assert_ne!(incorrect["activeActivity"]["task"], second_activity["task"]);
    let hint = command(
        "hint-second",
        incorrect["revision"].as_u64().unwrap(),
        json!({"type":"support","encounterId":second_activity["id"],"kind":"hint"}),
    );
    let hinted = repo.execute(&identity_a, &hint).unwrap();
    assert!(
        hinted["activeActivity"]["revealedSupport"]["text"]
            .as_str()
            .unwrap()
            .contains("question")
    );
    let forged = command(
        "unissued-question",
        second_begun["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":second_activity["id"],"variantId":"M03-invented-00","answer":answer_for(&second_activity)}),
    );
    assert_eq!(
        repo.execute(&identity_a, &forged),
        Err(Error::RevisionConflict)
    );
    assert_eq!(repo.read(&identity_a).unwrap(), hinted);
    let retry_correct = command(
        "retry-correct",
        second_begun["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":second_activity["id"],"variantId":second_activity["variantId"],"answer":answer_for(&second_activity)}),
    );
    let second_completed = repo.execute(&identity_a, &retry_correct).unwrap();
    assert_eq!(second_completed["lastFeedback"]["result"], "correct");
    let m03 = second_completed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|skill| skill["skillId"] == "M-K-001")
        .unwrap();
    assert_eq!(m03["eligibleChecks"], 1);
    assert_eq!(m03["correctChecks"], 0);

    // Fail after the command has staged its receipt/checkpoint/event. Every write rolls back.
    let (_, rollback_active) = begin(&repo, &identity_a, &second_completed, "begin-rollback");
    let rollback_answer = command(
        "rollback-answer",
        rollback_active["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":rollback_active["activeActivity"]["id"],"answer":answer_for(&rollback_active["activeActivity"])}),
    );
    let before_event_count = row_count(&mut admin, "mission_learning_events", profile);
    let mut failing = repo.clone();
    failing.fail_before_commit = true;
    assert_eq!(
        failing.execute(&identity_a, &rollback_answer),
        Err(Error::Unavailable)
    );
    assert_eq!(repo.read(&identity_a).unwrap(), rollback_active);
    assert_eq!(
        row_count(&mut admin, "mission_learning_events", profile),
        before_event_count
    );
    let rollback_committed = repo.execute(&identity_a, &rollback_answer).unwrap();
    assert_eq!(rollback_committed["lastFeedback"]["result"], "correct");

    // Same-command concurrent begin publishes exactly one response/encounter.
    let race_request = command(
        "race-begin",
        rollback_committed["revision"].as_u64().unwrap(),
        json!({"type":"begin"}),
    );
    let mut workers = Vec::new();
    for _ in 0..2 {
        let repo = repo.clone();
        let identity = identity_a.clone();
        let request = race_request.clone();
        workers.push(std::thread::spawn(move || {
            repo.execute(&identity, &request)
        }));
    }
    let race_first = workers.remove(0).join().unwrap().unwrap();
    let race_second = workers.remove(0).join().unwrap().unwrap();
    assert_eq!(race_first, race_second);
    assert_eq!(
        race_first["activeActivity"]["id"],
        race_second["activeActivity"]["id"]
    );

    assert_eq!(repo.read(&foreign), Err(Error::Forbidden));
    assert_eq!(repo.execute(&foreign, &race_request), Err(Error::Forbidden));
    let mut runtime = Client::connect(&restricted, NoTls).unwrap();
    runtime
        .execute(
            "SELECT set_config('app.parent_id',$1,false)",
            &[&other_parent],
        )
        .unwrap();
    for table in [
        "mission_learning_progress",
        "mission_learning_command_receipts",
        "mission_learning_events",
    ] {
        assert_eq!(row_count(&mut runtime, table, profile), 0);
        let row = admin.query_one("SELECT relrowsecurity,relforcerowsecurity FROM pg_class WHERE oid=$1::text::regclass", &[&format!("wonderwilds.{table}")]).unwrap();
        assert!(row.get::<_, bool>(0) && row.get::<_, bool>(1));
    }
    assert!(runtime.execute(
        "INSERT INTO wonderwilds.mission_learning_progress(profile_id,revision,checkpoint,digest) VALUES($1::text::uuid,0,'{}',repeat('0',64))",
        &[&profile],
    ).is_err());
    assert_eq!(row_count(&mut admin, "progress", profile), 0);
    assert_eq!(row_count(&mut admin, "game_events", profile), 0);
    assert_eq!(row_count(&mut admin, "story_command_receipts", profile), 1);

    // Distinct items continue within the replacement skill across verified sessions.
    let mut current_story = story_active;
    let mut practice_attempts = 0_u8;
    let before_journey_event_count = row_count(&mut admin, "mission_learning_events", profile);
    for index in 0..5 {
        let identity = if index % 2 == 0 {
            &identity_a
        } else {
            &identity_b
        };
        current_story = travel(&story, identity, "workshop");
        let current = repo.read(identity).unwrap();
        let started = if current["activeActivity"].is_null() {
            begin(&repo, identity, &current, &format!("journey-begin-{index}")).1
        } else {
            current
        };
        let response = submit(
            &repo,
            identity,
            &started,
            &format!("journey-answer-{index}"),
            answer_for(&started["activeActivity"]),
        );
        assert_eq!(response["lastFeedback"]["result"], "correct");
        assert_eq!(
            story.read(identity).unwrap()["revision"],
            current_story["revision"]
        );
        practice_attempts += 1;
    }
    let current = repo.read(&identity_b).unwrap();
    assert_eq!(current["skills"].as_array().unwrap().len(), 736);
    assert!(
        current["skills"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["status"] != "ready_for_next"),
        "activity completion invented mastery"
    );
    assert_eq!(row_count(&mut admin, "progress", profile), 0);
    assert_eq!(row_count(&mut admin, "learning_events", profile), 0);
    assert_eq!(row_count(&mut admin, "game_events", profile), 0);

    // Every new starter can be issued, taught, resumed and persisted without inventing mastery.
    let mut explored = std::collections::BTreeSet::new();
    let mut checked_interactions = std::collections::BTreeSet::new();
    for index in 0..20 {
        let before = repo.read(&identity_b).unwrap();
        let skill = before["frontierSkillId"].as_str().unwrap().to_owned();
        explored.insert(skill.clone());
        let (_, started) = begin(
            &repo,
            &identity_b,
            &before,
            &format!("starter-begin-{index}"),
        );
        let activity = &started["activeActivity"];
        assert_eq!(activity["skillId"], skill);
        assert_eq!(activity["task"]["kind"], "question");
        assert_eq!(repo.read(&identity_b).unwrap()["activeActivity"], *activity);
        let support = command(
            &format!("starter-help-{index}"),
            started["revision"].as_u64().unwrap(),
            json!({"type":"support","encounterId":activity["id"],"kind":"worked_example"}),
        );
        let taught = repo.execute(&identity_b, &support).unwrap();
        assert_eq!(repo.execute(&identity_b, &support).unwrap(), taught);
        let kind = activity["task"]["interaction"]["kind"].as_str().unwrap();
        checked_interactions.insert(kind.to_owned());
        let completion = command(
            &format!("starter-complete-{index}"),
            taught["revision"].as_u64().unwrap(),
            if kind == "workshop" {
                json!({"type":"finish_together","encounterId":activity["id"]})
            } else {
                json!({"type":"answer","encounterId":activity["id"],"variantId":activity["variantId"],"answer":answer_for(activity)})
            },
        );
        let after = repo.execute(&identity_b, &completion).unwrap();
        assert_eq!(repo.execute(&identity_b, &completion).unwrap(), after);
        let progress = after["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["skillId"] == skill)
            .unwrap();
        // Supported items cannot add independent checks.
        assert!(progress["eligibleChecks"].as_u64().unwrap() <= 10);
        assert_eq!(
            story.read(&identity_b).unwrap()["revision"],
            current_story["revision"]
        );
    }
    assert!(
        explored.len() >= 2,
        "ten finished items should advance practice"
    );
    assert!(!checked_interactions.is_empty());
    assert_eq!(repo.read(&identity_b).unwrap()["available"], true);

    // Durable full event replay agrees with the compact <=60-item checkpoint.
    let loaded = {
        let mut client = Client::connect(&restricted, NoTls).unwrap();
        let mut tx = client.transaction().unwrap();
        PostgresRepository::own_profile(&mut tx, &identity_b).unwrap();
        let loaded = PostgresRepository::load(&mut tx, profile).unwrap();
        PostgresRepository::verify_history(&mut tx, profile, &loaded).unwrap();
        tx.commit().unwrap();
        loaded
    };
    assert!(loaded.policy.observations.len() <= 60);
    let final_event_count = row_count(&mut admin, "mission_learning_events", profile);
    assert_eq!(
        final_event_count,
        before_journey_event_count + i64::from(practice_attempts) + 40
    );
    let checkpoint_bytes: i32 = admin.query_one("SELECT octet_length(checkpoint::text) FROM wonderwilds.mission_learning_progress WHERE profile_id=$1::text::uuid", &[&profile]).unwrap().get(0);
    assert!(
        checkpoint_bytes < 65_536,
        "bounded policy checkpoint grew to {checkpoint_bytes} bytes"
    );
    assert_eq!(repo.execute(&identity_a, &begin_request).unwrap(), begun);

    exercise_age_setup(&mut admin, &restricted, parent, other_parent);
    exercise_wrong_answer_struggle_review(&mut admin, &restricted, parent);
    exercise_inline_steps(&mut admin, &restricted, parent);
    exercise_project_steps(&mut admin, &restricted, parent);

    // Export includes the mission checkpoint, immutable events, and command receipts; delete cascades them.
    let verified = VerifiedContext {
        parent_id: parent.into(),
        profile_id: profile.into(),
        reauthenticated_at: 10,
    };
    let mut lifecycle = PostgresIdentity::new(Client::connect(&restricted, NoTls).unwrap());
    let export = lifecycle.export_profile(&verified, 11).unwrap();
    assert!(export["missionLearningProgress"].is_object());
    assert_eq!(
        export["missionLearningEvents"].as_array().unwrap().len(),
        final_event_count as usize
    );
    assert_eq!(
        export["missionLearningReceipts"].as_array().unwrap().len(),
        loaded.revision as usize
    );
    lifecycle.delete_profile(&verified, 11).unwrap();
    for table in [
        "mission_learning_progress",
        "mission_learning_command_receipts",
        "mission_learning_events",
        "story_progress",
        "story_command_receipts",
    ] {
        assert_eq!(
            row_count(&mut admin, table, profile),
            0,
            "profile delete left rows in {table}"
        );
    }
}

fn exercise_inline_steps(admin: &mut Client, restricted: &str, parent: &str) {
    let profile = "72000000-0000-0000-0000-000000000003";
    admin.execute("INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES($1::text::uuid,$2::text::uuid,'beginning')", &[&profile,&parent]).unwrap();
    let identity = Identity {
        parent_id: parent.into(),
        profile_id: profile.into(),
        session_id: "inline-synthetic-session".into(),
    };
    let repo = PostgresRepository::new(restricted.into());
    let story = StoryRepository::new(restricted.into());
    travel(&story, &identity, "workshop");
    let at_workshop = story.read(&identity).unwrap();
    let arrival = story_action(&at_workshop, "travel", Some("cove"));
    let candidate = story
        .generation_state(&identity, &arrival)
        .unwrap()
        .unwrap();
    let content = json!({"name":"Lumi","personality":"A curious listener.","sprite":"flutter","greeting":"Shall we listen?","title":"The quiet hollow","premise":"Find what makes the hollow hum.","steps":[
        {"label":"Listen at the hollow.","shape":"hollow","learningBridge":"Help organise our discovery markers so we can keep track of the sounds."},
        {"label":"Look beneath the leaves.","shape":"leaf"},
        {"label":"Notice the smooth stones.","shape":"stones"}
    ],"payoff":"Lumi and you shared the hollow's song."});
    let plan = crate::story::planning::ValidatedPlan::generated(&candidate, content, true).unwrap();
    let offered = story
        .execute_planned(&identity, &arrival, Some(&plan))
        .unwrap();
    let start = offered["sceneInput"]["availableActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["action"]["topicId"] == "start_neighbour_story")
        .unwrap();
    let accepted = story
        .execute(
            &identity,
            &command(
                "inline-accept",
                offered["revision"].as_u64().unwrap(),
                json!({"type":"choose","actionId":start["id"]}),
            ),
        )
        .unwrap();
    let begin_step = |story_snapshot: &Value, learning: &Value, id: &str| {
        let action = story_snapshot["sceneInput"]["availableActions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["action"]["type"] == "inspect")
            .unwrap();
        command(
            id,
            learning["revision"].as_u64().unwrap(),
            json!({"type":"begin_step","actionId":action["id"],"storyRevision":story_snapshot["revision"]}),
        )
    };
    let initial = repo.read(&identity).unwrap();
    let travel_action = accepted["sceneInput"]["availableActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["action"]["type"] == "travel")
        .unwrap();
    assert_eq!(repo.execute(&identity, &command("inline-invalid-travel", 0, json!({"type":"begin_step","actionId":travel_action["id"],"storyRevision":accepted["revision"]}))), Err(Error::InvalidInput));
    let begin_request = begin_step(&accepted, &initial, "inline-begin-1");
    let mut stale_begin = begin_request.clone();
    stale_begin["payload"]["storyRevision"] = json!(0);
    assert_eq!(
        repo.execute(&identity, &stale_begin),
        Err(Error::RevisionConflict)
    );
    let first = repo.execute(&identity, &begin_request).unwrap();
    assert_eq!(repo.execute(&identity, &begin_request).unwrap(), first);
    assert_eq!(
        repo.read(&identity).unwrap()["activeActivity"],
        first["activeActivity"]
    );
    assert_eq!(
        first["activeActivity"]["storyStep"]["introduction"],
        "Pip has a little challenge for you."
    );
    assert_eq!(
        first["activeActivity"]["task"]["interaction"]["kind"],
        "number_entry"
    );
    let answer = command(
        "inline-answer-1",
        first["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":first["activeActivity"]["id"],"answer":answer_for(&first["activeActivity"])}),
    );
    let failing = PostgresRepository {
        connection: restricted.into(),
        fail_before_commit: true,
    };
    assert_eq!(failing.execute(&identity, &answer), Err(Error::Unavailable));
    assert_eq!(
        story.read(&identity).unwrap(),
        accepted,
        "story advancement rolled back with learning"
    );
    assert_eq!(repo.read(&identity).unwrap(), first);
    let correct = repo.execute(&identity, &answer).unwrap();
    assert_eq!(correct["lastFeedback"]["result"], "correct");
    let second_story = story.read(&identity).unwrap();
    assert_eq!(
        second_story["revision"].as_u64().unwrap(),
        accepted["revision"].as_u64().unwrap() + 1
    );
    assert_eq!(repo.execute(&identity, &answer).unwrap(), correct);
    assert_eq!(story.read(&identity).unwrap(), second_story);
    story.verify_history(&identity).unwrap();

    let second = repo
        .execute(
            &identity,
            &begin_step(&second_story, &correct, "inline-begin-2"),
        )
        .unwrap();
    assert_eq!(
        second["activeActivity"]["storyStep"]["introduction"],
        "Pip has a little challenge for you."
    );
    assert_eq!(second["activeActivity"]["skillId"], "M-K-001");
    let wrong = wrong_answer_for(&second["activeActivity"]);
    let incorrect = submit(&repo, &identity, &second, "inline-wrong", wrong);
    assert_eq!(incorrect["lastFeedback"]["result"], "incorrect");
    assert_eq!(story.read(&identity).unwrap(), second_story);
    let together = command(
        "inline-together",
        incorrect["revision"].as_u64().unwrap(),
        json!({"type":"finish_together","encounterId":incorrect["activeActivity"]["id"]}),
    );
    let assisted = repo.execute(&identity, &together).unwrap();
    assert_eq!(assisted["lastFeedback"]["result"], "assisted");
    let event: Value = admin.query_one("SELECT record FROM wonderwilds.mission_learning_events WHERE profile_id=$1::text::uuid ORDER BY sequence DESC LIMIT 1", &[&profile]).unwrap().get(0);
    assert_eq!(
        event["observation"]["evidence"]["eventKind"],
        "worked_example"
    );
    assert_eq!(event["observation"]["evidence"]["result"], "not_assessed");
    assert_eq!(
        event["observation"]["evidence"]["support"]["workedExample"],
        true
    );
    assert_eq!(
        assisted["skills"][0]["correctChecks"],
        correct["skills"][0]["correctChecks"]
    );
    let third_story = story.read(&identity).unwrap();
    assert_eq!(
        third_story["revision"].as_u64().unwrap(),
        second_story["revision"].as_u64().unwrap() + 1
    );
    assert_eq!(repo.execute(&identity, &together).unwrap(), assisted);
    assert_eq!(story.read(&identity).unwrap(), third_story);
    story.verify_history(&identity).unwrap();

    let third = repo
        .execute(
            &identity,
            &begin_step(&third_story, &assisted, "inline-begin-3"),
        )
        .unwrap();
    let moved = travel(&story, &identity, "workshop");
    let stale_finish = command(
        "inline-stale-finish",
        third["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":third["activeActivity"]["id"],"variantId":third["activeActivity"]["variantId"],"answer":answer_for(&third["activeActivity"])}),
    );
    // The child moved elsewhere: save the correct academic answer and close,
    // without performing an action at the old location or granting its reward.
    let completed = repo.execute(&identity, &stale_finish).unwrap();
    assert!(completed.get("activeActivity").is_none());
    assert_eq!(completed["lastFeedback"]["result"], "correct");
    assert_eq!(story.read(&identity).unwrap(), moved);
    assert_eq!(repo.execute(&identity, &stale_finish).unwrap(), completed);
    assert_eq!(story.read(&identity).unwrap(), moved);
    story.verify_history(&identity).unwrap();
    // The story action was completed elsewhere before the child saved: finish
    // learning without repeating that action, its inventory effect or rewards.
    let returned = travel(
        &story,
        &identity,
        third_story["locationId"].as_str().unwrap(),
    );
    let fourth = repo
        .execute(
            &identity,
            &begin_step(&returned, &completed, "inline-begin-4"),
        )
        .unwrap();
    let external = returned["sceneInput"]["availableActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| {
            matches!(
                a["action"]["type"].as_str(),
                Some("inspect" | "collect" | "exchange" | "assemble")
            )
        })
        .unwrap();
    let externally_done = story
        .execute(
            &identity,
            &command(
                "inline-completed-elsewhere",
                returned["revision"].as_u64().unwrap(),
                json!({"type":"choose","actionId":external["id"]}),
            ),
        )
        .unwrap();
    let later_answer = command(
        "inline-answer-after-external-completion",
        fourth["revision"].as_u64().unwrap(),
        json!({"type":"answer","encounterId":fourth["activeActivity"]["id"],"variantId":fourth["activeActivity"]["variantId"],"answer":answer_for(&fourth["activeActivity"])}),
    );
    let later_completed = repo.execute(&identity, &later_answer).unwrap();
    assert_eq!(later_completed["lastFeedback"]["result"], "correct");
    assert!(later_completed.get("activeActivity").is_none());
    assert_eq!(story.read(&identity).unwrap(), externally_done);
    assert_eq!(
        repo.execute(&identity, &later_answer).unwrap(),
        later_completed
    );
    assert_eq!(story.read(&identity).unwrap(), externally_done);
    story.verify_history(&identity).unwrap();
    let mut client = Client::connect(restricted, NoTls).unwrap();
    let mut tx = client.transaction().unwrap();
    PostgresRepository::own_profile(&mut tx, &identity).unwrap();
    let loaded = PostgresRepository::load(&mut tx, profile).unwrap();
    PostgresRepository::verify_history(&mut tx, profile, &loaded).unwrap();
    tx.commit().unwrap();
}

fn exercise_project_steps(admin: &mut Client, restricted: &str, parent: &str) {
    let profile = "72000000-0000-0000-0000-000000000004";
    admin.execute("INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES($1::text::uuid,$2::text::uuid,'beginning')", &[&profile,&parent]).unwrap();
    let identity = Identity {
        parent_id: parent.into(),
        profile_id: profile.into(),
        session_id: "project-synthetic-session".into(),
    };
    let repo = PostgresRepository::new(restricted.into());
    let story = StoryRepository::new(restricted.into());
    travel(&story, &identity, "workshop");
    let at = story.read(&identity).unwrap();
    let arrival = story_action(&at, "travel", Some("cove"));
    let candidate = story
        .generation_state(&identity, &arrival)
        .unwrap()
        .unwrap();
    let content = json!({"name":"Wren","personality":"A thoughtful maker.","sprite":"flutter","greeting":"Let's make a seat.",
        "title":"Your resting corner","premise":"Choose a look and build a corner next door.","payoff":"Your starry corner is ready.","completeOnLastStep":true,
        "steps":[{"mechanic":"choose_style","label":"Choose a design","shape":"leaf","locationId":"cove"},
            {"mechanic":"gather_wood","label":"Gather project wood","shape":"hollow","locationId":"cove"},
            {"mechanic":"craft_planks","label":"Make project planks","shape":"stones","locationId":"cove"},
            {"mechanic":"build_seat","label":"Build the resting corner","shape":"trail","locationId":"fern_hollow"}]});
    let plan = crate::story::planning::ValidatedPlan::generated(&candidate, content, true).unwrap();
    let offered = story
        .execute_planned(&identity, &arrival, Some(&plan))
        .unwrap();
    assert_eq!(story.execute(&identity, &arrival).unwrap(), offered);
    let accepted = story
        .execute(&identity, &story_action(&offered, "talk", None))
        .unwrap();
    let design = accepted["sceneInput"]["availableActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["action"]["optionId"] == "starry")
        .unwrap();
    let request = command(
        "project-design",
        accepted["revision"].as_u64().unwrap(),
        json!({"type":"choose","actionId":design["id"]}),
    );
    story.execute(&identity, &request).unwrap();
    for index in 0..3 {
        if index == 2 {
            travel(&story, &identity, "fern_hollow");
        }
        let before = story.read(&identity).unwrap();
        let learning = repo.read(&identity).unwrap();
        let action = before["sceneInput"]["availableActions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| {
                ["sourceId", "objectId"].iter().any(|field| {
                    a["action"][*field]
                        .as_str()
                        .is_some_and(|id| id.starts_with("neighbour_marina_"))
                })
            })
            .unwrap();
        let begun = repo.execute(&identity, &command(&format!("project-begin-{index}"), learning["revision"].as_u64().unwrap(), json!({"type":"begin_step","actionId":action["id"],"storyRevision":before["revision"]}))).unwrap();
        assert!(
            begun["activeActivity"].is_object(),
            "project step binds without an active Pip mission"
        );
        let finish = command(
            &format!("project-finish-{index}"),
            begun["revision"].as_u64().unwrap(),
            json!({"type":"finish_together","encounterId":begun["activeActivity"]["id"]}),
        );
        if index == 0 {
            let mut faulty = repo.clone();
            faulty.fail_before_commit = true;
            assert_eq!(faulty.execute(&identity, &finish), Err(Error::Unavailable));
            assert_eq!(
                story.read(&identity).unwrap(),
                before,
                "rolled-back learning cannot gather supplies"
            );
            assert_eq!(
                repo.read(&identity).unwrap()["activeActivity"],
                begun["activeActivity"]
            );
        }
        let completed = repo.execute(&identity, &finish).unwrap();
        let after = story.read(&identity).unwrap();
        assert_eq!(repo.execute(&identity, &finish).unwrap(), completed);
        assert_eq!(
            story.read(&identity).unwrap(),
            after,
            "retry cannot repeat a resource or project effect"
        );
        let inventory = after["sceneInput"]["context"]["inventory"]
            .as_array()
            .unwrap();
        if index < 2 {
            assert!(inventory.iter().any(|item| item["itemId"]
                == if index == 0 { "wood" } else { "planks" }
                && item["quantity"] == 3));
        }
        if index == 2 {
            let quest = after["sceneInput"]["neighbourMissions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|q| q["characterId"] == "marina")
                .unwrap();
            assert_eq!(quest["status"], "completed");
            assert_eq!(after["locationId"], "fern_hollow");
            assert!(
                after["sceneInput"]["here"]["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|o| o["id"] == "project_fern_hollow_seat" && o["state"] == "starry")
            );
            assert!(
                !inventory
                    .iter()
                    .any(|item| item["itemId"] == "wood" || item["itemId"] == "planks")
            );
        }
        assert_eq!(
            StoryRepository::new(restricted.into())
                .read(&identity)
                .unwrap(),
            after
        );
        assert_eq!(story.verify_history(&identity).unwrap(), after);
    }
}

fn exercise_age_setup(admin: &mut Client, restricted: &str, parent: &str, other_parent: &str) {
    let profile = "72000000-0000-0000-0000-000000000009";
    admin.execute("INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES($1::text::uuid,$2::text::uuid,'beginning')", &[&profile,&parent]).unwrap();
    let identity = Identity {
        parent_id: parent.into(),
        profile_id: profile.into(),
        session_id: "age-setup-session".into(),
    };
    let foreign = Identity {
        parent_id: other_parent.into(),
        ..identity.clone()
    };
    let repo = PostgresRepository::new(restricted.into());
    let initial = repo.read(&identity).unwrap();
    assert!(initial["learnerAge"].is_null());
    // Out-of-range signup ages are rejected.
    assert!(repo.initialize_signup_age(&identity, 3).is_err());
    assert!(repo.initialize_signup_age(&identity, 13).is_err());
    let request = command("set-starting-age", 0, json!({"type":"set_age","age":8}));
    assert!(repo.execute(&foreign, &request).is_err());
    let mut failing = repo.clone();
    failing.fail_before_commit = true;
    assert!(failing.execute(&identity, &request).is_err());
    assert_eq!(repo.read(&identity).unwrap(), initial);
    let saved = repo.execute(&identity, &request).unwrap();
    assert_eq!(saved["learnerAge"], 8);
    // initialize_signup_age must never overwrite an existing saved age.
    repo.initialize_signup_age(&identity, 11).unwrap();
    assert_eq!(repo.read(&identity).unwrap()["learnerAge"], 8);
    assert!(
        saved["frontierSkillId"]
            .as_str()
            .unwrap()
            .starts_with("M-3-")
    );
    assert_eq!(repo.execute(&identity, &request).unwrap(), saved);
    assert_eq!(
        PostgresRepository::new(restricted.into())
            .read(&identity)
            .unwrap(),
        saved
    );
    assert_eq!(row_count(admin, "mission_learning_events", profile), 0);
    let story = StoryRepository::new(restricted.into());
    let initial_story = story.read(&identity).unwrap();
    story
        .execute(
            &identity,
            &story_action(&initial_story, "accept_mission", None),
        )
        .unwrap();
    let (_, begun) = begin(&repo, &identity, &saved, "age-first-practice");
    assert!(
        begun["activeActivity"]["skillId"]
            .as_str()
            .unwrap()
            .starts_with("M-3-")
    );
    assert!(
        repo.execute(
            &identity,
            &command(
                "change-age-during-practice",
                2,
                json!({"type":"set_age","age":6})
            )
        )
        .is_err()
    );
    assert_eq!(repo.read(&identity).unwrap()["learnerAge"], 8);
    let abandoned = repo
        .execute(
            &identity,
            &command(
                "age-put-aside",
                2,
                json!({"type":"abandon","encounterId":begun["activeActivity"]["id"]}),
            ),
        )
        .unwrap();
    let changed = repo
        .execute(
            &identity,
            &command(
                "change-age-after-practice",
                abandoned["revision"].as_u64().unwrap(),
                json!({"type":"set_age","age":6}),
            ),
        )
        .unwrap();
    assert_eq!(changed["learnerAge"], 6);
    assert_eq!(
        repo.execute(&identity, &request).unwrap(),
        saved,
        "Old exact retry cannot overwrite newer age"
    );
    assert_eq!(repo.read(&identity).unwrap()["learnerAge"], 6);
    let verified = VerifiedContext {
        parent_id: parent.into(),
        profile_id: profile.into(),
        reauthenticated_at: 10,
    };
    let mut lifecycle = PostgresIdentity::new(Client::connect(restricted, NoTls).unwrap());
    let export = lifecycle.export_profile(&verified, 11).unwrap();
    assert!(
        export["missionLearningProgress"]
            .to_string()
            .contains("learnerAge")
    );
    lifecycle.delete_profile(&verified, 11).unwrap();
    assert_eq!(row_count(admin, "mission_learning_progress", profile), 0);
}

fn exercise_wrong_answer_struggle_review(admin: &mut Client, restricted: &str, parent: &str) {
    let profile = "72000000-0000-0000-0000-000000000010";
    admin.execute("INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES($1::text::uuid,$2::text::uuid,'beginning')", &[&profile,&parent]).unwrap();
    let identity = Identity {
        parent_id: parent.into(),
        profile_id: profile.into(),
        session_id: "struggle-review-session".into(),
    };
    let repo = PostgresRepository::new(restricted.into());
    let story = StoryRepository::new(restricted.into());
    let initial_story = story.read(&identity).unwrap();
    story
        .execute(
            &identity,
            &story_action(&initial_story, "accept_mission", None),
        )
        .unwrap();

    let set_age = repo
        .execute(
            &identity,
            &command("struggle-set-age", 0, json!({"type":"set_age","age":8})),
        )
        .unwrap();
    let (_, begun) = begin(&repo, &identity, &set_age, "struggle-begin");
    let first_activity = begun["activeActivity"].clone();
    let original_skill = first_activity["skillId"].as_str().unwrap().to_owned();
    assert!(original_skill.starts_with("M-3-"), "got {original_skill}");

    // First wrong answer on item 1 records first_check=true (struggles=1) and swaps to item 2.
    let wrong1 = wrong_answer_for(&first_activity);
    let after_first = submit(&repo, &identity, &begun, "struggle-wrong-1", wrong1);
    assert_eq!(after_first["lastFeedback"]["result"], "incorrect");
    assert_eq!(
        after_first["lastFeedback"]["variantId"],
        first_activity["variantId"]
    );
    let second_activity = after_first["activeActivity"].clone();
    assert_eq!(second_activity["skillId"], original_skill);
    assert_ne!(second_activity["variantId"], first_activity["variantId"]);

    // Second wrong answer on the newly issued item 2 must also be a first check,
    // reaching struggles=2 and immediately switching active practice to a prerequisite.
    let wrong2 = wrong_answer_for(&second_activity);
    let after_second = submit(&repo, &identity, &after_first, "struggle-wrong-2", wrong2);
    assert_eq!(after_second["lastFeedback"]["result"], "incorrect");
    assert_eq!(
        after_second["lastFeedback"]["variantId"],
        second_activity["variantId"]
    );
    let original_summary = after_second["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["skillId"] == original_skill)
        .unwrap();
    assert_eq!(original_summary["eligibleChecks"], 2);
    assert_eq!(original_summary["correctChecks"], 0);
    assert!(
        original_summary["nextStep"]
            .as_str()
            .unwrap()
            .contains("prerequisite"),
        "expected prerequisite review nextStep, got {}",
        original_summary["nextStep"]
    );
    let prereq_activity = after_second["activeActivity"].clone();
    assert_ne!(
        prereq_activity["skillId"].as_str().unwrap(),
        original_skill,
        "2 struggles on a skill with prerequisites must switch to prerequisite review"
    );

    // Solving the prerequisite item completes cleanly and replays validly from the event journal.
    let solved = submit(
        &repo,
        &identity,
        &after_second,
        "struggle-prereq-ok",
        answer_for(&prereq_activity),
    );
    assert_eq!(solved["lastFeedback"]["result"], "correct");
    assert!(solved["activeActivity"].is_null());

    let mut client = Client::connect(restricted, NoTls).unwrap();
    let mut tx = client.transaction().unwrap();
    PostgresRepository::own_profile(&mut tx, &identity).unwrap();
    let loaded = PostgresRepository::load(&mut tx, profile).unwrap();
    PostgresRepository::verify_history(&mut tx, profile, &loaded).unwrap();
    tx.commit().unwrap();
}
