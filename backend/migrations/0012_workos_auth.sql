BEGIN;
CREATE TABLE wonderwilds.auth_states (
    state_digest bytea PRIMARY KEY CHECK (octet_length(state_digest) = 32),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz
);
REVOKE ALL ON wonderwilds.auth_states FROM PUBLIC;

-- Maps verified external (issuer, subject) tuples to their parent_id so
-- complete_verified_login can bind app.parent_id before touching RLS-enforced
-- wonderwilds.parents, even when the migration owner does not have BYPASSRLS.
CREATE TABLE wonderwilds.identity_bindings (
    identity_issuer text NOT NULL,
    identity_subject text NOT NULL,
    parent_id uuid NOT NULL UNIQUE REFERENCES wonderwilds.parents(id) ON DELETE CASCADE,
    PRIMARY KEY (identity_issuer, identity_subject)
);
REVOKE ALL ON wonderwilds.identity_bindings FROM PUBLIC;

CREATE FUNCTION wonderwilds.create_auth_state(
    p_state_digest bytea,
    p_expires_at timestamptz
) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
BEGIN
    DELETE FROM wonderwilds.auth_states WHERE expires_at <= now() OR consumed_at IS NOT NULL;
    INSERT INTO wonderwilds.auth_states(state_digest, expires_at)
    VALUES (p_state_digest, p_expires_at);
END;
$$;

CREATE FUNCTION wonderwilds.consume_auth_state(
    p_state_digest bytea
) RETURNS boolean
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
DECLARE
    consumed integer;
BEGIN
    UPDATE wonderwilds.auth_states
       SET consumed_at = now()
     WHERE state_digest = p_state_digest
       AND consumed_at IS NULL
       AND expires_at > now();
    GET DIAGNOSTICS consumed = ROW_COUNT;
    RETURN consumed = 1;
END;
$$;

-- Runs only after the backend has cryptographically/server-to-server verified
-- an external identity assertion (such as WorkOS AuthKit authorization code).
CREATE FUNCTION wonderwilds.complete_verified_login(
    p_issuer text,
    p_subject text,
    p_token_digest bytea,
    p_csrf_digest bytea,
    p_expires_at timestamptz,
    p_reauthenticated_at timestamptz
) RETURNS TABLE(parent_id uuid, profile_id uuid)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
DECLARE
    v_parent_id uuid;
    v_profile_id uuid;
BEGIN
    IF length(trim(coalesce(p_issuer, ''))) = 0 OR length(trim(coalesce(p_subject, ''))) = 0 THEN
        RAISE EXCEPTION 'invalid identity subject' USING ERRCODE = '22023';
    END IF;

    SELECT b.parent_id
      INTO v_parent_id
      FROM wonderwilds.identity_bindings b
     WHERE b.identity_issuer = p_issuer
       AND b.identity_subject = p_subject;

    IF v_parent_id IS NULL THEN
        BEGIN
            v_parent_id := gen_random_uuid();
            PERFORM set_config('app.parent_id', v_parent_id::text, true);
            INSERT INTO wonderwilds.parents(id, identity_issuer, identity_subject)
            VALUES (v_parent_id, p_issuer, p_subject);
            INSERT INTO wonderwilds.identity_bindings(identity_issuer, identity_subject, parent_id)
            VALUES (p_issuer, p_subject, v_parent_id);
        EXCEPTION WHEN unique_violation THEN
            SELECT b.parent_id
              INTO v_parent_id
              FROM wonderwilds.identity_bindings b
             WHERE b.identity_issuer = p_issuer
               AND b.identity_subject = p_subject;
            IF v_parent_id IS NULL THEN
                RAISE;
            END IF;
            PERFORM set_config('app.parent_id', v_parent_id::text, true);
        END;
    ELSE
        PERFORM set_config('app.parent_id', v_parent_id::text, true);
    END IF;

    SELECT p.id
      INTO v_profile_id
      FROM wonderwilds.profiles p
     WHERE p.parent_id = v_parent_id
     ORDER BY p.created_at, p.id
     LIMIT 1;

    IF v_profile_id IS NULL THEN
        INSERT INTO wonderwilds.profiles(parent_id, ability_band)
        VALUES (v_parent_id, 'growing')
        RETURNING id INTO v_profile_id;
    END IF;

    INSERT INTO wonderwilds.sessions(
        token_digest,
        csrf_digest,
        parent_id,
        expires_at,
        reauthenticated_at
    )
    VALUES (
        p_token_digest,
        p_csrf_digest,
        v_parent_id,
        p_expires_at,
        p_reauthenticated_at
    );

    RETURN QUERY SELECT v_parent_id, v_profile_id;
END;
$$;

CREATE FUNCTION wonderwilds.lookup_session_context(
    p_token_digest bytea
) RETURNS TABLE(
    parent_id uuid,
    profile_id uuid,
    csrf_digest bytea,
    expires_at bigint,
    revoked boolean
)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
DECLARE
    v_parent_id uuid;
    v_profile_id uuid;
    v_csrf_digest bytea;
    v_expires_at bigint;
    v_revoked boolean;
BEGIN
    SELECT s.parent_id,
           s.csrf_digest,
           extract(epoch FROM s.expires_at)::bigint,
           s.revoked_at IS NOT NULL
      INTO v_parent_id, v_csrf_digest, v_expires_at, v_revoked
      FROM wonderwilds.sessions s
     WHERE s.token_digest = p_token_digest;

    IF v_parent_id IS NULL THEN
        RETURN;
    END IF;

    PERFORM set_config('app.parent_id', v_parent_id::text, true);

    SELECT p.id
      INTO v_profile_id
      FROM wonderwilds.profiles p
     WHERE p.parent_id = v_parent_id
     ORDER BY p.created_at, p.id
     LIMIT 1;

    IF v_profile_id IS NULL THEN
        RETURN;
    END IF;

    RETURN QUERY SELECT v_parent_id, v_profile_id, v_csrf_digest, v_expires_at, v_revoked;
END;
$$;

CREATE FUNCTION wonderwilds.revoke_session(
    p_token_digest bytea
) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
BEGIN
    UPDATE wonderwilds.sessions
       SET revoked_at = now()
     WHERE token_digest = p_token_digest
       AND revoked_at IS NULL;
END;
$$;

REVOKE ALL ON FUNCTION wonderwilds.create_auth_state(bytea, timestamptz) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.consume_auth_state(bytea) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.complete_verified_login(text, text, bytea, bytea, timestamptz, timestamptz) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.lookup_session_context(bytea) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.revoke_session(bytea) FROM PUBLIC;

DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        GRANT EXECUTE ON FUNCTION wonderwilds.create_auth_state(bytea, timestamptz) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.consume_auth_state(bytea) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.complete_verified_login(text, text, bytea, bytea, timestamptz, timestamptz) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.lookup_session_context(bytea) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.revoke_session(bytea) TO ww_demo_runtime;
    END IF;
END $$;
COMMIT;
