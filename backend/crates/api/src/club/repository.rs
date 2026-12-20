use crate::game::{Error, Identity};
use postgres::Transaction;
use serde_json::{Value, json};
use wonderwilds_domain::club::{self, ClubDefinition, ClubState};

const STORAGE: &str = "club-storage-1";

#[derive(Clone)]
pub struct Repository {
    connection: Option<String>,
    #[cfg(test)]
    fail_before_commit: bool,
}
impl Repository {
    pub fn new(connection: Option<String>) -> Self {
        Self {
            connection,
            #[cfg(test)]
            fail_before_commit: false,
        }
    }
    pub(crate) fn connection(&self) -> Option<&str> {
        self.connection.as_deref()
    }
    pub fn readiness(&self) -> Result<(), Error> {
        let mut client = crate::db::connect(self.connection.as_deref().ok_or(Error::Unavailable)?)
            .map_err(|_| Error::Unavailable)?;
        let ready:bool=client.query_one("SELECT to_regclass('wonderwilds.club_progress') IS NOT NULL AND to_regclass('wonderwilds.club_command_receipts') IS NOT NULL",&[]).map_err(|_|Error::Unavailable)?.get(0);
        definition()?;
        if ready {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
    pub fn run(&self, identity: &Identity, request: Option<&Value>) -> Result<Value, Error> {
        if let Some(r) = request {
            wonderwilds_contracts::validate("ClubCommand", r).map_err(|_| Error::InvalidInput)?;
        }
        let mut c = crate::db::connect(self.connection.as_deref().ok_or(Error::Unavailable)?)
            .map_err(|_| Error::Unavailable)?;
        let mut tx = c.transaction().map_err(|_| Error::Unavailable)?;
        own(&mut tx, identity)?;
        if let Some(r) = request
            && let Some(row)=tx.query_opt("SELECT request,response,digest FROM wonderwilds.club_command_receipts WHERE profile_id=$1::text::uuid AND command_id=$2",&[&identity.profile_id,&r["commandId"].as_str().ok_or(Error::InvalidInput)?]).map_err(|_|Error::Unavailable)? {
            if row.get::<_,Value>(0)!=*r {return Err(Error::RevisionConflict)}
            let response:Value=row.get(1);
            if row.get::<_,String>(2)!=crate::persistence::receipt(r,&response,&json!({})) {return Err(Error::Unavailable)}
            wonderwilds_contracts::validate("ClubSnapshot",&response).map_err(|_|Error::Unavailable)?;
            tx.commit().map_err(|_|Error::Unavailable)?;
            return Ok(response)
        }
        if request.is_some() {
            crate::persistence::take_budget(&mut tx, &identity.profile_id, "club")?;
        }
        let (mut revision, mut state) = load(&mut tx, identity)?;
        let def = definition()?;
        let mut effect = None;
        if let Some(r) = request {
            if r["expectedRevision"].as_u64() != Some(revision) {
                return Err(Error::RevisionConflict);
            }
            let payload = &r["payload"];
            if payload["type"] == "adopt" {
                if state.is_some() || blocked(&mut tx, identity)? {
                    return Err(Error::RevisionConflict);
                }
                let starter = payload
                    .get("starter_friend")
                    .and_then(|value| value.as_str());
                state = Some(club::adopt_with_starter(&def, starter).map_err(domain_error)?);
                effect = Some(club::ClubEffect::Notice {
                    title: "Welcome to the Rescue Club".into(),
                    text: "Clover Valley is waiting. Follow the paths and meet your neighbours."
                        .into(),
                });
            } else {
                let current = state.as_ref().ok_or(Error::NotFound)?;
                let command: club::ClubCommand =
                    serde_json::from_value(payload.clone()).map_err(|_| Error::InvalidInput)?;
                let out = club::apply(&def, current, &command).map_err(domain_error)?;
                effect = Some(out.effect);
                state = Some(out.state);
            }
            revision += 1;
            save(
                &mut tx,
                identity,
                revision,
                state.as_ref().ok_or(Error::Unavailable)?,
            )?;
        }
        let response = projection(&def, revision, state.as_ref(), effect)?;
        if let Some(r) = request {
            tx.execute("INSERT INTO wonderwilds.club_command_receipts(profile_id,command_id,revision,request,response,digest) VALUES($1::text::uuid,$2,$3,$4,$5,$6)",&[&identity.profile_id,&r["commandId"].as_str().ok_or(Error::InvalidInput)?,&(revision as i64),r,&response,&crate::persistence::receipt(r,&response,&json!({}))]).map_err(|_|Error::Unavailable)?;
        }
        #[cfg(test)]
        if self.fail_before_commit {
            return Err(Error::Unavailable);
        }
        tx.commit().map_err(|_| Error::Unavailable)?;
        Ok(response)
    }
}
pub(crate) fn definition() -> Result<ClubDefinition, Error> {
    wonderwilds_content::club().map_err(|_| Error::Unavailable)
}
fn domain_error(e: club::ClubError) -> Error {
    match e {
        club::ClubError::VersionMismatch | club::ClubError::InvalidContent(_) => Error::Unavailable,
        club::ClubError::LearningRequired => Error::Forbidden,
        club::ClubError::IllegalAction => Error::InvalidInput,
    }
}
fn own(tx: &mut Transaction<'_>, identity: &Identity) -> Result<(), Error> {
    tx.batch_execute("SET LOCAL statement_timeout='2000ms';SET LOCAL lock_timeout='1000ms';")
        .map_err(|_| Error::Unavailable)?;
    tx.query_one(
        "SELECT set_config('app.parent_id',$1,true)",
        &[&identity.parent_id],
    )
    .map_err(|_| Error::Unavailable)?;
    if tx.query_opt("SELECT id FROM wonderwilds.profiles WHERE id=$1::text::uuid AND parent_id=$2::text::uuid FOR UPDATE",&[&identity.profile_id,&identity.parent_id]).map_err(|_|Error::Unavailable)?.is_none(){return Err(Error::Forbidden)}
    Ok(())
}
fn load(tx: &mut Transaction<'_>, identity: &Identity) -> Result<(u64, Option<ClubState>), Error> {
    let row=tx.query_opt("SELECT revision,checkpoint FROM wonderwilds.club_progress WHERE profile_id=$1::text::uuid",&[&identity.profile_id]).map_err(|_|Error::Unavailable)?;
    match row {
        None => Ok((0, None)),
        Some(row) => {
            let value: Value = row.get(1);
            let stored = crate::persistence::unwrap(&value, STORAGE)?;
            let def = definition()?;
            let current_fingerprint = crate::persistence::digest(
                &serde_json::to_value(&def).map_err(|_| Error::Unavailable)?,
            );
            let same_content = stored["contentFingerprint"] == current_fingerprint;
            let loaded: ClubState =
                serde_json::from_value(stored["club"].clone()).map_err(|_| Error::Unavailable)?;
            let state = if same_content {
                loaded
            } else {
                club::upgrade_compatible(&def, &loaded).map_err(domain_error)?
            };
            let revision = row.get::<_, i64>(0) as u64;
            let receipt=tx.query_opt("SELECT revision,request,response,digest FROM wonderwilds.club_command_receipts WHERE profile_id=$1::text::uuid ORDER BY revision DESC LIMIT 1",&[&identity.profile_id]).map_err(|_|Error::Unavailable)?.ok_or(Error::Unavailable)?;
            let response: Value = receipt.get(2);
            if receipt.get::<_, i64>(0) as u64 != revision
                || receipt.get::<_, String>(3)
                    != crate::persistence::receipt(&receipt.get(1), &response, &json!({}))
            {
                return Err(Error::Unavailable);
            }
            if same_content {
                // The projection is deterministic in the stored state, so the latest
                // receipt must reproduce it exactly; a torn or partial write cannot.
                let expected = projection(&def, revision, Some(&state), None)?;
                if response["club"] != expected["club"] {
                    return Err(Error::Unavailable);
                }
            }
            Ok((revision, Some(state)))
        }
    }
}
fn save(
    tx: &mut Transaction<'_>,
    identity: &Identity,
    revision: u64,
    state: &ClubState,
) -> Result<(), Error> {
    let value = crate::persistence::envelope(
        STORAGE,
        json!({"contentFingerprint":crate::persistence::digest(&serde_json::to_value(definition()?).map_err(|_|Error::Unavailable)?),"club":state}),
    );
    tx.execute("INSERT INTO wonderwilds.club_progress(profile_id,revision,checkpoint) VALUES($1::text::uuid,$2,$3) ON CONFLICT(profile_id) DO UPDATE SET revision=EXCLUDED.revision,checkpoint=EXCLUDED.checkpoint",&[&identity.profile_id,&(revision as i64),&value]).map_err(|_|Error::Unavailable)?;
    Ok(())
}
fn blocked(tx: &mut Transaction<'_>, identity: &Identity) -> Result<bool, Error> {
    crate::mission_learning::repository::pending_activity(tx, identity)
}
fn projection(
    def: &ClubDefinition,
    revision: u64,
    state: Option<&ClubState>,
    effect: Option<club::ClubEffect>,
) -> Result<Value, Error> {
    let mut value = json!({
        "schemaVersion":"1.0",
        "revision":revision,
        "adopted":state.is_some(),
    });
    if let Some(s) = state {
        value["contentVersion"] = json!(def.version);
        value["rulesVersion"] = json!(club::RULES_VERSION);
        value["club"] = serde_json::to_value(club::snapshot(def, s).map_err(domain_error)?)
            .map_err(|_| Error::Unavailable)?;
    }
    if let Some(effect) = effect {
        value["effect"] = serde_json::to_value(effect).map_err(|_| Error::Unavailable)?;
    }
    wonderwilds_contracts::validate("ClubSnapshot", &value).map_err(|_| Error::Unavailable)?;
    Ok(value)
}
/// Resolve and freeze the learning join against current club state.
pub(crate) fn club_learning_step(
    tx: &mut Transaction<'_>,
    identity: &Identity,
    target: &club::LearningTarget,
    revision: u64,
) -> Result<club::ClubLearningStep, Error> {
    let (rev, state) = load(tx, identity)?;
    if rev != revision {
        return Err(Error::RevisionConflict);
    }
    let state = state.ok_or(Error::NotFound)?;
    let def = definition()?;
    club::learning_step(&def, &state, target, revision).map_err(domain_error)
}
/// Commit a verified learning completion inside the mission-learning transaction.
pub(crate) fn complete_club_learning(
    tx: &mut Transaction<'_>,
    identity: &Identity,
    step: &club::ClubLearningStep,
    command_id: &str,
    independent: bool,
) -> Result<(), Error> {
    let def = definition()?;
    if step.content_version != def.version || step.rules_version != club::RULES_VERSION {
        return Err(Error::Unavailable);
    }
    let (rev, state) = load(tx, identity)?;
    let mut current = state.ok_or(Error::Unavailable)?;
    let Some(effect) = club::complete_learning_with_support(&def, &mut current, step, independent)
        .map_err(domain_error)?
    else {
        return Ok(());
    };
    let revision = rev + 1;
    save(tx, identity, revision, &current)?;
    let response = projection(&def, revision, Some(&current), Some(effect))?;
    let request = json!({"schemaVersion":"1.0","commandId":format!("learning-{}",crate::game::digest_id(command_id)),"expectedRevision":rev,"payload":{"type":"interact","entity_id":"learning-completion"}});
    tx.execute("INSERT INTO wonderwilds.club_command_receipts(profile_id,command_id,revision,request,response,digest) VALUES($1::text::uuid,$2,$3,$4,$5,$6)",&[&identity.profile_id,&request["commandId"].as_str().ok_or(Error::Unavailable)?,&(revision as i64),&request,&response,&crate::persistence::receipt(&request,&response,&json!({}))]).map_err(|_|Error::Unavailable)?;
    Ok(())
}
/// Load an arbitrary household profile's ClubState inside an already-locked RLS transaction.
pub(crate) fn load_profile_state(
    tx: &mut Transaction<'_>,
    parent_id: &str,
    profile_id: &str,
) -> Result<(u64, Option<ClubState>), Error> {
    let identity = Identity {
        parent_id: parent_id.to_owned(),
        profile_id: profile_id.to_owned(),
        session_id: String::new(),
    };
    load(tx, &identity)
}
/// Save an updated ClubState and deterministic receipt for a household profile inside an
/// already-locked RLS transaction (used by Link Cable swaps and Rescue Relay rewards).
pub(crate) fn save_profile_state_with_receipt(
    tx: &mut Transaction<'_>,
    parent_id: &str,
    profile_id: &str,
    previous_revision: u64,
    state: &ClubState,
    effect: club::ClubEffect,
    command_key: &str,
) -> Result<u64, Error> {
    let identity = Identity {
        parent_id: parent_id.to_owned(),
        profile_id: profile_id.to_owned(),
        session_id: String::new(),
    };
    let def = definition()?;
    let revision = previous_revision + 1;
    save(tx, &identity, revision, state)?;
    let response = projection(&def, revision, Some(state), Some(effect))?;
    let request = json!({
        "schemaVersion": "1.0",
        "commandId": format!("link-{}", crate::game::digest_id(command_key)),
        "expectedRevision": previous_revision,
        "payload": {"type": "interact", "entity_id": "link-cable"}
    });
    tx.execute(
        "INSERT INTO wonderwilds.club_command_receipts(profile_id,command_id,revision,request,response,digest) VALUES($1::text::uuid,$2,$3,$4,$5,$6)",
        &[
            &identity.profile_id,
            &request["commandId"].as_str().ok_or(Error::Unavailable)?,
            &(revision as i64),
            &request,
            &response,
            &crate::persistence::receipt(&request, &response, &json!({})),
        ],
    )
    .map_err(|_| Error::Unavailable)?;
    Ok(revision)
}
#[cfg(test)]
mod tests {
    use wonderwilds_domain::club;

    #[test]
    fn adopted_projection_with_effect_matches_wire_schema() {
        let def = super::definition().expect("club content loads");
        let state = club::adopt(&def);
        let effect = club::ClubEffect::Notice {
            title: "Welcome".into(),
            text: "Clover Valley is waiting.".into(),
        };
        let value = super::projection(&def, 1, Some(&state), Some(effect))
            .expect("adopted snapshot validates against ClubSnapshot");
        assert_eq!(value["adopted"], true);
        assert!(
            value.to_string().len() <= 262_144,
            "adopted ClubSnapshot receipt ({} bytes) must fit within 0016_club_receipt_capacity.sql limit",
            value.to_string().len()
        );
    }
}
