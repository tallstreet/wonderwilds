BEGIN;

CREATE INDEX IF NOT EXISTS sessions_parent ON wonderwilds.sessions (parent_id);
CREATE INDEX IF NOT EXISTS sessions_expires_at ON wonderwilds.sessions (expires_at);
CREATE INDEX IF NOT EXISTS sessions_revoked_at
    ON wonderwilds.sessions (revoked_at)
    WHERE revoked_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS auth_states_expires_at ON wonderwilds.auth_states (expires_at);

-- Deletes one bounded batch of expired authentication data. A guest parent is
-- unreachable once every session has ended (its random subject cannot be
-- presented again and upgrades need a live session), so guests whose sessions
-- all ended before the retention cutoff are deleted through delete_profile,
-- which records tombstones and queues export objects for the deletion worker.
CREATE FUNCTION wonderwilds.purge_expired_auth(
    p_retention_seconds bigint,
    p_batch_size integer
) RETURNS TABLE(
    sessions_deleted bigint,
    guest_parents_deleted bigint,
    auth_states_deleted bigint
)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
DECLARE
    v_cutoff timestamptz;
    v_parent_id uuid;
    v_profile_id uuid;
    v_guests bigint := 0;
    v_sessions bigint := 0;
    v_states bigint := 0;
BEGIN
    IF p_retention_seconds IS NULL
        OR p_retention_seconds < 3600
        OR p_batch_size IS NULL
        OR p_batch_size NOT BETWEEN 1 AND 5000 THEN
        RAISE EXCEPTION 'invalid retention request' USING ERRCODE = '22023';
    END IF;
    v_cutoff := now() - make_interval(secs => p_retention_seconds);

    FOR v_parent_id IN
        SELECT b.parent_id
          FROM wonderwilds.identity_bindings b
         WHERE b.identity_issuer = 'anonymous'
           AND NOT EXISTS (
               SELECT 1
                 FROM wonderwilds.sessions s
                WHERE s.parent_id = b.parent_id
                  AND s.expires_at >= v_cutoff
                  AND (s.revoked_at IS NULL OR s.revoked_at >= v_cutoff)
           )
         LIMIT p_batch_size
    LOOP
        PERFORM set_config('app.parent_id', v_parent_id::text, true);
        PERFORM 1
           FROM wonderwilds.parents p
          WHERE p.id = v_parent_id
            AND p.identity_issuer = 'anonymous'
          FOR UPDATE SKIP LOCKED;
        CONTINUE WHEN NOT FOUND;
        FOR v_profile_id IN
            SELECT pr.id FROM wonderwilds.profiles pr WHERE pr.parent_id = v_parent_id
        LOOP
            PERFORM wonderwilds.delete_profile(v_profile_id);
        END LOOP;
        DELETE FROM wonderwilds.parents p WHERE p.id = v_parent_id;
        v_guests := v_guests + 1;
    END LOOP;
    PERFORM set_config('app.parent_id', '', true);

    WITH doomed AS (
        SELECT s.token_digest
          FROM wonderwilds.sessions s
         WHERE s.expires_at < v_cutoff
            OR s.revoked_at < v_cutoff
         LIMIT p_batch_size
         FOR UPDATE SKIP LOCKED
    )
    DELETE FROM wonderwilds.sessions s
     USING doomed d
     WHERE s.token_digest = d.token_digest;
    GET DIAGNOSTICS v_sessions = ROW_COUNT;

    WITH doomed AS (
        SELECT a.state_digest
          FROM wonderwilds.auth_states a
         WHERE a.expires_at < v_cutoff
         LIMIT p_batch_size
         FOR UPDATE SKIP LOCKED
    )
    DELETE FROM wonderwilds.auth_states a
     USING doomed d
     WHERE a.state_digest = d.state_digest;
    GET DIAGNOSTICS v_states = ROW_COUNT;

    RETURN QUERY SELECT v_sessions, v_guests, v_states;
END;
$$;

REVOKE ALL ON FUNCTION wonderwilds.purge_expired_auth(bigint, integer) FROM PUBLIC;

DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        GRANT EXECUTE ON FUNCTION wonderwilds.purge_expired_auth(bigint, integer) TO ww_demo_runtime;
    END IF;
END $$;

COMMIT;
