//! Synchronous PostgreSQL identity/lifecycle adapter. Run in a blocking executor.
//! The caller supplies a Client configured with verified TLS in production, or a
//! private Unix socket for local synthetic tests. No connection URI is logged.
use super::{ConsentRecord, Error, REAUTH_WINDOW_SECONDS, constant_time_eq};
use ::postgres::Client;
use serde_json::Value;

#[derive(Debug)]
pub enum RepositoryError {
    Access(Error),
    Storage(::postgres::Error),
}

impl From<::postgres::Error> for RepositoryError {
    fn from(error: ::postgres::Error) -> Self {
        Self::Storage(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedContext {
    pub parent_id: String,
    pub profile_id: String,
    pub reauthenticated_at: u64,
}

impl VerifiedContext {
    pub fn require_recent_reauthentication(&self, now: u64) -> Result<(), Error> {
        if now < self.reauthenticated_at || now - self.reauthenticated_at > REAUTH_WINDOW_SECONDS {
            return Err(Error::Forbidden);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub parent_id: String,
    pub profile_id: String,
    pub csrf_digest: [u8; 32],
    pub expires_at: u64,
    pub identity_issuer: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildProfile {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learner_age: Option<u8>,
    pub adopted: bool,
}

pub const MAX_PROFILES_PER_PARENT: usize = 12;

pub fn validate_display_name(raw: &str) -> Result<String, Error> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if len == 0 || len > 40 || trimmed.chars().any(|c| c.is_control()) {
        return Err(Error::InvalidInput);
    }
    Ok(trimmed.to_string())
}

pub(crate) fn allowed_configured_origin(origin: &str) -> bool {
    origin.starts_with("https://")
        || origin.starts_with("http://127.0.0.1:")
        || origin.starts_with("http://localhost:")
}

pub struct PostgresIdentity {
    client: Client,
}

impl PostgresIdentity {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    pub fn authenticate_context(
        &mut self,
        token_digest: &[u8; 32],
        csrf_digest: Option<&[u8; 32]>,
        origin: Option<&str>,
        configured_origin: &str,
        profile_id: &str,
        now: u64,
    ) -> Result<VerifiedContext, RepositoryError> {
        let mut transaction = self.client.transaction()?;
        let row = transaction.query_opt(
            "SELECT parent_id::text, csrf_digest, extract(epoch FROM expires_at)::bigint, extract(epoch FROM reauthenticated_at)::bigint, revoked_at IS NOT NULL FROM wonderwilds.sessions WHERE token_digest = $1",
            &[&&token_digest[..]],
        )?.ok_or(RepositoryError::Access(Error::Unauthenticated))?;
        let parent_id: String = row.get(0);
        let stored_csrf: Vec<u8> = row.get(1);
        let expires_at: i64 = row.get(2);
        let reauthenticated_at: i64 = row.get(3);
        let revoked: bool = row.get(4);
        if revoked
            || expires_at < 0
            || now >= expires_at as u64
            || reauthenticated_at < 0
            || now < reauthenticated_at as u64
        {
            return Err(RepositoryError::Access(Error::Unauthenticated));
        }
        if let Some(submitted_csrf) = csrf_digest {
            let stored: [u8; 32] = stored_csrf
                .try_into()
                .map_err(|_| RepositoryError::Access(Error::Unauthenticated))?;
            if !allowed_configured_origin(configured_origin)
                || origin != Some(configured_origin)
                || !constant_time_eq(&stored, submitted_csrf)
            {
                return Err(RepositoryError::Access(Error::Forbidden));
            }
        }
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&parent_id],
        )?;
        let owns_profile = transaction
            .query_opt(
                "SELECT id FROM wonderwilds.profiles WHERE id::text = $1 AND parent_id::text = $2",
                &[&profile_id, &parent_id],
            )?
            .is_some();
        if !owns_profile {
            return Err(RepositoryError::Access(Error::Forbidden));
        }
        transaction.commit()?;
        Ok(VerifiedContext {
            parent_id,
            profile_id: profile_id.into(),
            reauthenticated_at: reauthenticated_at as u64,
        })
    }

    pub fn create_profile(
        &mut self,
        verified_parent_id: &str,
        ability_band: &str,
    ) -> Result<String, RepositoryError> {
        if !matches!(ability_band, "beginning" | "growing" | "stretching") {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&verified_parent_id],
        )?;
        let profile_id = transaction.query_one(
            "INSERT INTO wonderwilds.profiles(parent_id, ability_band) VALUES($1::text::uuid, $2) RETURNING id::text",
            &[&verified_parent_id, &ability_band],
        )?.get(0);
        transaction.commit()?;
        Ok(profile_id)
    }

    pub fn list_profiles(
        &mut self,
        verified_parent_id: &str,
    ) -> Result<Vec<ChildProfile>, RepositoryError> {
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&verified_parent_id],
        )?;
        let rows = transaction.query(
            "SELECT p.id::text, p.display_name, mlp.checkpoint->'state'->>'learnerAge', cp.profile_id IS NOT NULL \
             FROM wonderwilds.profiles p \
             LEFT JOIN wonderwilds.mission_learning_progress mlp ON mlp.profile_id = p.id \
             LEFT JOIN wonderwilds.club_progress cp ON cp.profile_id = p.id \
             WHERE p.parent_id::text = $1 \
             ORDER BY p.created_at ASC, p.id ASC \
             LIMIT $2",
            &[&verified_parent_id, &(MAX_PROFILES_PER_PARENT as i64)],
        )?;
        let mut profiles = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.get(0);
            let display_name: Option<String> = row.get(1);
            let age_text: Option<String> = row.get(2);
            let learner_age = age_text
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|age| (4..=12).contains(age));
            let adopted: bool = row.get(3);
            profiles.push(ChildProfile {
                id,
                display_name,
                learner_age,
                adopted,
            });
        }
        transaction.commit()?;
        Ok(profiles)
    }

    pub fn create_child_profile(
        &mut self,
        verified_parent_id: &str,
        display_name: &str,
    ) -> Result<String, RepositoryError> {
        let clean = validate_display_name(display_name).map_err(RepositoryError::Access)?;
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&verified_parent_id],
        )?;
        // Serialize concurrent profile creations for the same parent so the cap cannot be bypassed.
        transaction.query_one(
            "SELECT pg_advisory_xact_lock(hashtext($1))",
            &[&verified_parent_id],
        )?;
        let existing: i64 = transaction
            .query_one(
                "SELECT count(*) FROM wonderwilds.profiles WHERE parent_id::text = $1",
                &[&verified_parent_id],
            )?
            .get(0);
        if existing >= MAX_PROFILES_PER_PARENT as i64 {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let profile_id: String = transaction
            .query_one(
                "INSERT INTO wonderwilds.profiles(parent_id, ability_band, display_name) VALUES($1::text::uuid, 'beginning', $2) RETURNING id::text",
                &[&verified_parent_id, &clean],
            )?
            .get(0);
        transaction.commit()?;
        Ok(profile_id)
    }

    pub fn rename_child_profile(
        &mut self,
        verified_parent_id: &str,
        profile_id: &str,
        display_name: &str,
    ) -> Result<(), RepositoryError> {
        if profile_id.len() != 36 {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let clean = validate_display_name(display_name).map_err(RepositoryError::Access)?;
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&verified_parent_id],
        )?;
        let updated = transaction.execute(
            "UPDATE wonderwilds.profiles SET display_name = $1 WHERE id::text = $2 AND parent_id::text = $3",
            &[&clean, &profile_id, &verified_parent_id],
        )?;
        if updated == 0 {
            return Err(RepositoryError::Access(Error::Forbidden));
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn rollback_child_profile(
        &mut self,
        verified_parent_id: &str,
        profile_id: &str,
    ) -> Result<(), RepositoryError> {
        if profile_id.len() != 36 {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&verified_parent_id],
        )?;
        transaction.query_one(
            "SELECT wonderwilds.delete_profile($1::text::uuid)",
            &[&profile_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn export_profile(
        &mut self,
        context: &VerifiedContext,
        now: u64,
    ) -> Result<Value, RepositoryError> {
        context
            .require_recent_reauthentication(now)
            .map_err(RepositoryError::Access)?;
        let mut transaction = self
            .client
            .build_transaction()
            .isolation_level(::postgres::IsolationLevel::RepeatableRead)
            .start()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&context.parent_id],
        )?;
        let result = transaction
            .query_one(
                "SELECT wonderwilds.export_profile($1::text::uuid)",
                &[&context.profile_id],
            )?
            .get(0);
        transaction.commit()?;
        Ok(result)
    }

    pub fn record_consent(
        &mut self,
        context: &VerifiedContext,
        consent: &ConsentRecord,
    ) -> Result<(), RepositoryError> {
        let recorded_at = consent.recorded_at as f64;
        let revoked_at = consent.revoked_at.map(|time| time as f64);
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&context.parent_id],
        )?;
        transaction.execute("INSERT INTO wonderwilds.consent_records(profile_id, notice_version, purpose, recorded_at, revoked_at) VALUES($1::text::uuid, $2, $3, to_timestamp($4::double precision), to_timestamp($5::double precision))", &[&context.profile_id, &consent.notice_version, &consent.purpose, &recorded_at, &revoked_at])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn delete_profile(
        &mut self,
        context: &VerifiedContext,
        now: u64,
    ) -> Result<(), RepositoryError> {
        context
            .require_recent_reauthentication(now)
            .map_err(RepositoryError::Access)?;
        let mut transaction = self.client.transaction()?;
        transaction.query_one(
            "SELECT set_config('app.parent_id', $1, true)",
            &[&context.parent_id],
        )?;
        transaction.query_one(
            "SELECT wonderwilds.delete_profile($1::text::uuid)",
            &[&context.profile_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn create_auth_state(
        &mut self,
        state_digest: &[u8; 32],
        expires_at: u64,
    ) -> Result<(), RepositoryError> {
        self.create_auth_state_with_age(state_digest, expires_at, None)
    }

    pub fn create_auth_state_with_age(
        &mut self,
        state_digest: &[u8; 32],
        expires_at: u64,
        pending_age: Option<u8>,
    ) -> Result<(), RepositoryError> {
        if let Some(age) = pending_age
            && !(4..=12).contains(&age)
        {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let expires = expires_at as f64;
        let age_param: Option<i16> = pending_age.map(i16::from);
        self.client.query_one(
            "SELECT wonderwilds.create_auth_state_with_age($1, to_timestamp($2::double precision), $3)",
            &[&&state_digest[..], &expires, &age_param],
        )?;
        Ok(())
    }

    pub fn consume_auth_state(&mut self, state_digest: &[u8; 32]) -> Result<bool, RepositoryError> {
        Ok(self.consume_auth_state_with_age(state_digest)?.0)
    }

    pub fn consume_auth_state_with_age(
        &mut self,
        state_digest: &[u8; 32],
    ) -> Result<(bool, Option<u8>), RepositoryError> {
        let row = self.client.query_one(
            "SELECT consumed, pending_age FROM wonderwilds.consume_auth_state_with_age($1)",
            &[&&state_digest[..]],
        )?;
        let consumed: bool = row.get(0);
        let pending_age: Option<i16> = row.get(1);
        let age = match pending_age {
            Some(v) if (4..=12).contains(&v) => Some(v as u8),
            Some(_) => return Err(RepositoryError::Access(Error::InvalidInput)),
            None => None,
        };
        Ok((consumed, age))
    }

    pub fn complete_verified_login(
        &mut self,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), RepositoryError> {
        if issuer.trim().is_empty()
            || subject.trim().is_empty()
            || expires_at <= reauthenticated_at
            || token_digest == csrf_digest
        {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let expires = expires_at as f64;
        let reauth = reauthenticated_at as f64;
        let row = self.client.query_one(
            "SELECT parent_id::text, profile_id::text FROM wonderwilds.complete_verified_login($1, $2, $3, $4, to_timestamp($5::double precision), to_timestamp($6::double precision))",
            &[
                &issuer,
                &subject,
                &&token_digest[..],
                &&csrf_digest[..],
                &expires,
                &reauth,
            ],
        )?;
        Ok((row.get(0), row.get(1)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upgrade_anonymous_to_verified_login(
        &mut self,
        previous_token_digest: Option<&[u8; 32]>,
        issuer: &str,
        subject: &str,
        token_digest: &[u8; 32],
        csrf_digest: &[u8; 32],
        expires_at: u64,
        reauthenticated_at: u64,
    ) -> Result<(String, String), RepositoryError> {
        if issuer.trim().is_empty()
            || issuer.trim() == "anonymous"
            || subject.trim().is_empty()
            || expires_at <= reauthenticated_at
            || token_digest == csrf_digest
        {
            return Err(RepositoryError::Access(Error::InvalidInput));
        }
        let prev_param: Option<&[u8]> = previous_token_digest.map(|digest| &digest[..]);
        let expires = expires_at as f64;
        let reauth = reauthenticated_at as f64;
        let row = self.client.query_one(
            "SELECT parent_id::text, profile_id::text FROM wonderwilds.upgrade_anonymous_to_verified_login($1, $2, $3, $4, $5, to_timestamp($6::double precision), to_timestamp($7::double precision))",
            &[
                &prev_param,
                &issuer,
                &subject,
                &&token_digest[..],
                &&csrf_digest[..],
                &expires,
                &reauth,
            ],
        )?;
        Ok((row.get(0), row.get(1)))
    }

    pub fn lookup_session_context(
        &mut self,
        token_digest: &[u8; 32],
        now: u64,
    ) -> Result<Option<SessionSummary>, RepositoryError> {
        let row = self.client.query_opt(
            "SELECT parent_id::text, profile_id::text, csrf_digest, expires_at, revoked, identity_issuer FROM wonderwilds.lookup_session_context_with_issuer($1)",
            &[&&token_digest[..]],
        )?;
        let Some(row) = row else {
            return Ok(None);
        };
        let parent_id: String = row.get(0);
        let profile_id: String = row.get(1);
        let stored_csrf: Vec<u8> = row.get(2);
        let expires_at: i64 = row.get(3);
        let revoked: bool = row.get(4);
        let identity_issuer: String = row.get(5);
        if revoked || expires_at < 0 || now >= expires_at as u64 {
            return Ok(None);
        }
        let csrf_digest: [u8; 32] = stored_csrf
            .try_into()
            .map_err(|_| RepositoryError::Access(Error::Unauthenticated))?;
        Ok(Some(SessionSummary {
            parent_id,
            profile_id,
            csrf_digest,
            expires_at: expires_at as u64,
            identity_issuer,
        }))
    }

    pub fn revoke_session(&mut self, token_digest: &[u8; 32]) -> Result<(), RepositoryError> {
        self.client.query_one(
            "SELECT wonderwilds.revoke_session($1)",
            &[&&token_digest[..]],
        )?;
        Ok(())
    }

    pub fn purge_expired_auth(
        &mut self,
        retention_seconds: u64,
        batch_size: u32,
    ) -> Result<super::workos::AuthRetentionPurge, RepositoryError> {
        let retention = i64::try_from(retention_seconds)
            .map_err(|_| RepositoryError::Access(Error::InvalidInput))?;
        let batch =
            i32::try_from(batch_size).map_err(|_| RepositoryError::Access(Error::InvalidInput))?;
        let row = self.client.query_one(
            "SELECT sessions_deleted, guest_parents_deleted, auth_states_deleted FROM wonderwilds.purge_expired_auth($1, $2)",
            &[&retention, &batch],
        )?;
        let count = |index: usize| u64::try_from(row.get::<_, i64>(index)).unwrap_or(0);
        Ok(super::workos::AuthRetentionPurge {
            sessions: count(0),
            guest_parents: count(1),
            auth_states: count(2),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::postgres::NoTls;

    #[test]
    #[ignore = "requires a dedicated migrated synthetic PostgreSQL database in WW_IDENTITY_TEST_DATABASE_URL"]
    fn postgres_identity_ownership_export_revocation_and_delete() {
        let url = std::env::var("WW_IDENTITY_TEST_DATABASE_URL")
            .expect("dedicated synthetic database required");
        let mut operator = Client::connect(&url, NoTls).unwrap();
        operator.batch_execute("CREATE ROLE ww_identity_adapter_test NOLOGIN NOSUPERUSER NOBYPASSRLS;
            GRANT USAGE ON SCHEMA wonderwilds TO ww_identity_adapter_test;
            GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA wonderwilds TO ww_identity_adapter_test;
            GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA wonderwilds TO ww_identity_adapter_test;
            INSERT INTO wonderwilds.parents(id,identity_issuer,identity_subject) VALUES
            ('30000000-0000-0000-0000-000000000001','synthetic-adapter','a'),
            ('30000000-0000-0000-0000-000000000002','synthetic-adapter','b');").unwrap();
        for (token, csrf, parent) in [
            ([1u8; 32], [2u8; 32], "30000000-0000-0000-0000-000000000001"),
            ([3u8; 32], [4u8; 32], "30000000-0000-0000-0000-000000000002"),
        ] {
            operator.execute("INSERT INTO wonderwilds.sessions(token_digest,csrf_digest,parent_id,expires_at,reauthenticated_at) VALUES($1,$2,$3::text::uuid,to_timestamp(1000),to_timestamp(10))", &[&&token[..], &&csrf[..], &parent]).unwrap();
        }
        let mut runtime = Client::connect(&url, NoTls).unwrap();
        runtime
            .batch_execute("SET ROLE ww_identity_adapter_test")
            .unwrap();
        let mut repository = PostgresIdentity::new(runtime);
        let parent_a = "30000000-0000-0000-0000-000000000001";
        let profile = repository.create_profile(parent_a, "beginning").unwrap();
        assert!(
            repository
                .authenticate_context(&[3; 32], None, None, "https://game.example", &profile, 11)
                .is_err()
        );
        assert!(
            repository
                .authenticate_context(
                    &[1; 32],
                    Some(&[2; 32]),
                    Some("https://evil.example"),
                    "https://game.example",
                    &profile,
                    11
                )
                .is_err()
        );
        let context = repository
            .authenticate_context(
                &[1; 32],
                Some(&[2; 32]),
                Some("https://game.example"),
                "https://game.example",
                &profile,
                11,
            )
            .unwrap();
        repository
            .record_consent(
                &context,
                &ConsentRecord {
                    notice_version: "notice-1".into(),
                    purpose: "save-progress".into(),
                    recorded_at: 11,
                    revoked_at: Some(12),
                },
            )
            .unwrap();
        let export = repository.export_profile(&context, 12).unwrap();
        assert_eq!(export["profile"]["abilityBand"], "beginning");
        assert_eq!(export["consent"].as_array().unwrap().len(), 1);
        assert!(repository.export_profile(&context, 400).is_err());
        repository.delete_profile(&context, 12).unwrap();
        assert!(repository.export_profile(&context, 12).is_err());
        repository.revoke_session(&[1; 32]).unwrap();
        assert!(
            repository
                .authenticate_context(&[1; 32], None, None, "https://game.example", &profile, 13)
                .is_err()
        );
        assert_eq!(operator.query_one("SELECT count(*) FROM wonderwilds.deletion_tombstones WHERE profile_id::text=$1", &[&profile]).unwrap().get::<_,i64>(0),1);

        // WorkOS auth state, verified login provisioning, session lookup, isolation, and revocation
        let state_digest = [9u8; 32];
        let now_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        repository
            .create_auth_state(&state_digest, now_ts + 300)
            .unwrap();
        assert!(repository.consume_auth_state(&state_digest).unwrap());
        assert!(!repository.consume_auth_state(&state_digest).unwrap());

        let age_state_digest = [10u8; 32];
        assert!(
            repository
                .create_auth_state_with_age(&age_state_digest, now_ts + 300, Some(3))
                .is_err()
        );
        repository
            .create_auth_state_with_age(&age_state_digest, now_ts + 300, Some(8))
            .unwrap();
        assert_eq!(
            repository
                .consume_auth_state_with_age(&age_state_digest)
                .unwrap(),
            (true, Some(8))
        );
        assert_eq!(
            repository
                .consume_auth_state_with_age(&age_state_digest)
                .unwrap(),
            (false, None)
        );

        let (alice_parent, alice_profile) = repository
            .complete_verified_login(
                "workos",
                "user_01ALICE",
                &[11u8; 32],
                &[12u8; 32],
                now_ts + 3600,
                now_ts,
            )
            .unwrap();
        let (alice_parent_2, alice_profile_2) = repository
            .complete_verified_login(
                "workos",
                "user_01ALICE",
                &[13u8; 32],
                &[14u8; 32],
                now_ts + 3600,
                now_ts,
            )
            .unwrap();
        assert_eq!(alice_parent, alice_parent_2);
        assert_eq!(alice_profile, alice_profile_2);

        let (bob_parent, bob_profile) = repository
            .complete_verified_login(
                "workos",
                "user_01BOB",
                &[21u8; 32],
                &[22u8; 32],
                now_ts + 3600,
                now_ts,
            )
            .unwrap();
        assert_ne!(alice_profile, bob_profile);

        let summary = repository
            .lookup_session_context(&[11u8; 32], now_ts + 1)
            .unwrap()
            .unwrap();
        assert_eq!(summary.parent_id, alice_parent);
        assert_eq!(summary.profile_id, alice_profile);
        assert_eq!(summary.csrf_digest, [12u8; 32]);

        let alice_ctx = repository
            .authenticate_context(
                &[11u8; 32],
                Some(&[12u8; 32]),
                Some("http://127.0.0.1:5173"),
                "http://127.0.0.1:5173",
                &alice_profile,
                now_ts + 1,
            )
            .unwrap();
        // Multi-child profile creation, listing, renaming, and cross-parent isolation
        assert!(matches!(
            repository.create_child_profile(&alice_parent, "   "),
            Err(RepositoryError::Access(Error::InvalidInput))
        ));
        let alice_second = repository
            .create_child_profile(&alice_parent, "  Mia  ")
            .unwrap();
        repository
            .rename_child_profile(&alice_parent, &alice_profile, "Leo")
            .unwrap();
        assert!(matches!(
            repository.rename_child_profile(&alice_parent, &bob_profile, "Intruder"),
            Err(RepositoryError::Access(Error::Forbidden))
        ));
        let alice_profiles = repository.list_profiles(&alice_parent).unwrap();
        assert_eq!(alice_profiles.len(), 2);
        assert_eq!(alice_profiles[0].id, alice_profile);
        assert_eq!(alice_profiles[0].display_name.as_deref(), Some("Leo"));
        assert_eq!(alice_profiles[1].id, alice_second);
        assert_eq!(alice_profiles[1].display_name.as_deref(), Some("Mia"));
        let bob_profiles = repository.list_profiles(&bob_parent).unwrap();
        assert_eq!(bob_profiles.len(), 1);
        assert_eq!(bob_profiles[0].id, bob_profile);
        let alice_second_ctx = repository
            .authenticate_context(
                &[11u8; 32],
                Some(&[12u8; 32]),
                Some("http://127.0.0.1:5173"),
                "http://127.0.0.1:5173",
                &alice_second,
                now_ts + 1,
            )
            .unwrap();
        assert!(
            repository
                .authenticate_context(
                    &[11u8; 32],
                    Some(&[12u8; 32]),
                    Some("http://127.0.0.1:5173"),
                    "http://127.0.0.1:5173",
                    &bob_profile,
                    now_ts + 1,
                )
                .is_err()
        );
        let bob_ctx = repository
            .authenticate_context(
                &[21u8; 32],
                Some(&[22u8; 32]),
                Some("http://127.0.0.1:5173"),
                "http://127.0.0.1:5173",
                &bob_profile,
                now_ts + 1,
            )
            .unwrap();

        repository.revoke_session(&[11u8; 32]).unwrap();
        assert!(
            repository
                .lookup_session_context(&[11u8; 32], now_ts + 2)
                .unwrap()
                .is_none()
        );

        // Anonymous session creation, provider lookup, in-place WorkOS upgrade, and existing-account switch
        let (anon_parent, anon_profile) = repository
            .complete_verified_login(
                "anonymous",
                "anon-synthetic-1",
                &[31u8; 32],
                &[32u8; 32],
                now_ts + 3600,
                now_ts,
            )
            .unwrap();
        let anon_summary = repository
            .lookup_session_context(&[31u8; 32], now_ts + 1)
            .unwrap()
            .expect("active anonymous session");
        assert_eq!(anon_summary.parent_id, anon_parent);
        assert_eq!(anon_summary.profile_id, anon_profile);
        assert_eq!(anon_summary.identity_issuer, "anonymous");

        let (upgraded_parent, upgraded_profile) = repository
            .upgrade_anonymous_to_verified_login(
                Some(&[31u8; 32]),
                "workos",
                "user_synthetic_upgraded",
                &[33u8; 32],
                &[34u8; 32],
                now_ts + 3600,
                now_ts + 2,
            )
            .unwrap();
        assert_eq!(upgraded_parent, anon_parent);
        assert_eq!(upgraded_profile, anon_profile);
        assert!(
            repository
                .lookup_session_context(&[31u8; 32], now_ts + 3)
                .unwrap()
                .is_none(),
            "previous anonymous session must be revoked after upgrade"
        );
        let upgraded_summary = repository
            .lookup_session_context(&[33u8; 32], now_ts + 3)
            .unwrap()
            .expect("upgraded workos session");
        assert_eq!(upgraded_summary.identity_issuer, "workos");
        assert_eq!(upgraded_summary.profile_id, anon_profile);

        // A second anonymous visitor signing into the already-existing WorkOS account switches cleanly
        let (anon2_parent, anon2_profile) = repository
            .complete_verified_login(
                "anonymous",
                "anon-synthetic-2",
                &[41u8; 32],
                &[42u8; 32],
                now_ts + 3600,
                now_ts,
            )
            .unwrap();
        assert_ne!(anon2_parent, upgraded_parent);
        let anon2_ctx = repository
            .authenticate_context(
                &[41u8; 32],
                Some(&[42u8; 32]),
                Some("http://127.0.0.1:5173"),
                "http://127.0.0.1:5173",
                &anon2_profile,
                now_ts + 1,
            )
            .unwrap();
        let (switched_parent, switched_profile) = repository
            .upgrade_anonymous_to_verified_login(
                Some(&[41u8; 32]),
                "workos",
                "user_synthetic_upgraded",
                &[43u8; 32],
                &[44u8; 32],
                now_ts + 3600,
                now_ts + 2,
            )
            .unwrap();
        assert_eq!(switched_parent, upgraded_parent);
        assert_eq!(switched_profile, upgraded_profile);
        assert!(
            repository
                .lookup_session_context(&[41u8; 32], now_ts + 3)
                .unwrap()
                .is_none()
        );
        let switched_ctx = repository
            .authenticate_context(
                &[43u8; 32],
                Some(&[44u8; 32]),
                Some("http://127.0.0.1:5173"),
                "http://127.0.0.1:5173",
                &switched_profile,
                now_ts + 3,
            )
            .unwrap();

        repository.delete_profile(&alice_ctx, now_ts + 2).unwrap();
        repository
            .delete_profile(&alice_second_ctx, now_ts + 2)
            .unwrap();
        repository.delete_profile(&bob_ctx, now_ts + 2).unwrap();
        repository
            .delete_profile(&switched_ctx, now_ts + 3)
            .unwrap();
        repository.delete_profile(&anon2_ctx, now_ts + 3).unwrap();

        operator.batch_execute("DELETE FROM wonderwilds.parents WHERE identity_issuer IN ('synthetic-adapter','workos','anonymous'); DROP OWNED BY ww_identity_adapter_test; DROP ROLE ww_identity_adapter_test;").unwrap();
    }

    #[test]
    #[ignore = "requires a dedicated migrated synthetic PostgreSQL database in WW_IDENTITY_TEST_DATABASE_URL"]
    fn postgres_auth_retention_purges_expired_sessions_and_abandoned_guests() {
        let url = std::env::var("WW_IDENTITY_TEST_DATABASE_URL")
            .expect("dedicated synthetic database required");
        let mut operator = Client::connect(&url, NoTls).unwrap();
        operator.batch_execute("CREATE ROLE ww_auth_retention_test NOLOGIN NOSUPERUSER NOBYPASSRLS;
            GRANT USAGE ON SCHEMA wonderwilds TO ww_auth_retention_test;
            GRANT EXECUTE ON FUNCTION wonderwilds.purge_expired_auth(bigint, integer) TO ww_auth_retention_test;
            INSERT INTO wonderwilds.parents(id,identity_issuer,identity_subject) VALUES
            ('40000000-0000-0000-0000-000000000001','anonymous','retention-abandoned'),
            ('40000000-0000-0000-0000-000000000002','anonymous','retention-active'),
            ('40000000-0000-0000-0000-000000000003','workos','retention-verified'),
            ('40000000-0000-0000-0000-000000000004','anonymous','retention-recently-revoked');
            INSERT INTO wonderwilds.identity_bindings(identity_issuer,identity_subject,parent_id)
            SELECT identity_issuer, identity_subject, id FROM wonderwilds.parents WHERE identity_subject LIKE 'retention-%';
            INSERT INTO wonderwilds.profiles(id,parent_id,ability_band) VALUES
            ('41000000-0000-0000-0000-000000000001','40000000-0000-0000-0000-000000000001','growing'),
            ('41000000-0000-0000-0000-000000000002','40000000-0000-0000-0000-000000000002','growing'),
            ('41000000-0000-0000-0000-000000000003','40000000-0000-0000-0000-000000000003','growing'),
            ('41000000-0000-0000-0000-000000000004','40000000-0000-0000-0000-000000000004','growing');
            INSERT INTO wonderwilds.export_jobs(profile_id,status,expires_at,object_key) VALUES
            ('41000000-0000-0000-0000-000000000001','ready',now(),'retention-export');
            INSERT INTO wonderwilds.sessions(token_digest,csrf_digest,parent_id,expires_at,reauthenticated_at,revoked_at) VALUES
            (decode(repeat('a1',32),'hex'),decode(repeat('b1',32),'hex'),'40000000-0000-0000-0000-000000000001',now()-interval '8 days',now()-interval '9 days',NULL),
            (decode(repeat('a2',32),'hex'),decode(repeat('b2',32),'hex'),'40000000-0000-0000-0000-000000000002',now()+interval '1 day',now(),NULL),
            (decode(repeat('a3',32),'hex'),decode(repeat('b3',32),'hex'),'40000000-0000-0000-0000-000000000003',now()-interval '8 days',now()-interval '9 days',NULL),
            (decode(repeat('a4',32),'hex'),decode(repeat('b4',32),'hex'),'40000000-0000-0000-0000-000000000004',now()+interval '1 day',now()-interval '1 hour',now());
            INSERT INTO wonderwilds.auth_states(state_digest,expires_at) VALUES
            (decode(repeat('c1',32),'hex'),now()-interval '8 days'),
            (decode(repeat('c2',32),'hex'),now()+interval '5 minutes');").unwrap();

        let mut runtime = Client::connect(&url, NoTls).unwrap();
        runtime
            .batch_execute("SET ROLE ww_auth_retention_test")
            .unwrap();
        let mut repository = PostgresIdentity::new(runtime);
        assert!(repository.purge_expired_auth(60, 100).is_err());
        assert!(repository.purge_expired_auth(7 * 24 * 3600, 0).is_err());
        let purged = repository.purge_expired_auth(7 * 24 * 3600, 100).unwrap();
        assert!(purged.guest_parents >= 1);
        assert!(purged.sessions >= 1);
        assert!(purged.auth_states >= 1);

        let count = |operator: &mut Client, sql: &str| -> i64 {
            operator.query_one(sql, &[]).unwrap().get(0)
        };
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.parents WHERE identity_subject LIKE 'retention-%'"
            ),
            3
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.parents WHERE id='40000000-0000-0000-0000-000000000001'"
            ),
            0
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.identity_bindings WHERE identity_subject='retention-abandoned'"
            ),
            0
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.profiles WHERE id::text LIKE '41000000-%'"
            ),
            3
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.deletion_tombstones WHERE profile_id='41000000-0000-0000-0000-000000000001'"
            ),
            1
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.deletion_outbox WHERE profile_id='41000000-0000-0000-0000-000000000001' AND object_key='retention-export' AND completed_at IS NULL"
            ),
            1
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.sessions WHERE token_digest IN (decode(repeat('a1',32),'hex'),decode(repeat('a3',32),'hex'))"
            ),
            0
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.sessions WHERE token_digest IN (decode(repeat('a2',32),'hex'),decode(repeat('a4',32),'hex'))"
            ),
            2
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.auth_states WHERE state_digest=decode(repeat('c1',32),'hex')"
            ),
            0
        );
        assert_eq!(
            count(
                &mut operator,
                "SELECT count(*) FROM wonderwilds.auth_states WHERE state_digest=decode(repeat('c2',32),'hex')"
            ),
            1
        );

        operator.batch_execute("DELETE FROM wonderwilds.profiles WHERE id::text LIKE '41000000-%';
            DELETE FROM wonderwilds.parents WHERE identity_subject LIKE 'retention-%';
            DELETE FROM wonderwilds.auth_states WHERE state_digest=decode(repeat('c2',32),'hex');
            DELETE FROM wonderwilds.deletion_outbox WHERE object_key='retention-export';
            DELETE FROM wonderwilds.deletion_tombstones WHERE profile_id='41000000-0000-0000-0000-000000000001';
            DROP OWNED BY ww_auth_retention_test; DROP ROLE ww_auth_retention_test;").unwrap();
    }
}
