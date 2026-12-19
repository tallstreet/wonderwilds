BEGIN;

CREATE FUNCTION wonderwilds.lookup_session_context_with_issuer(
    p_token_digest bytea
) RETURNS TABLE(
    parent_id uuid,
    profile_id uuid,
    csrf_digest bytea,
    expires_at bigint,
    revoked boolean,
    identity_issuer text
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
    v_issuer text;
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

    SELECT b.identity_issuer
      INTO v_issuer
      FROM wonderwilds.identity_bindings b
     WHERE b.parent_id = v_parent_id;

    IF v_issuer IS NULL THEN
        SELECT p.identity_issuer
          INTO v_issuer
          FROM wonderwilds.parents p
         WHERE p.id = v_parent_id;
    END IF;

    RETURN QUERY SELECT v_parent_id, v_profile_id, v_csrf_digest, v_expires_at, v_revoked, coalesce(v_issuer, 'workos');
END;
$$;

-- Upgrades an active anonymous parent in-place when signing up with a brand-new
-- external identity (keeping all profiles, Rescue Club progress, and learning
-- history intact). If the external identity already belongs to an existing
-- account, or no active anonymous session was supplied, falls back to
-- complete_verified_login.
CREATE FUNCTION wonderwilds.upgrade_anonymous_to_verified_login(
    p_previous_token_digest bytea,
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
    v_existing_parent_id uuid;
    v_anon_parent_id uuid;
    v_profile_id uuid;
BEGIN
    IF length(trim(coalesce(p_issuer, ''))) = 0
        OR length(trim(coalesce(p_subject, ''))) = 0
        OR p_issuer = 'anonymous' THEN
        RAISE EXCEPTION 'invalid verified identity' USING ERRCODE = '22023';
    END IF;

    SELECT b.parent_id
      INTO v_existing_parent_id
      FROM wonderwilds.identity_bindings b
     WHERE b.identity_issuer = p_issuer
       AND b.identity_subject = p_subject;

    IF v_existing_parent_id IS NULL AND p_previous_token_digest IS NOT NULL THEN
        SELECT s.parent_id
          INTO v_anon_parent_id
          FROM wonderwilds.sessions s
          JOIN wonderwilds.identity_bindings b
            ON b.parent_id = s.parent_id
         WHERE s.token_digest = p_previous_token_digest
           AND s.revoked_at IS NULL
           AND s.expires_at > now()
           AND b.identity_issuer = 'anonymous';
    END IF;

    IF v_existing_parent_id IS NULL AND v_anon_parent_id IS NOT NULL THEN
        BEGIN
            PERFORM set_config('app.parent_id', v_anon_parent_id::text, true);
            UPDATE wonderwilds.parents
               SET identity_issuer = p_issuer,
                   identity_subject = p_subject
             WHERE id = v_anon_parent_id;
            UPDATE wonderwilds.identity_bindings b
               SET identity_issuer = p_issuer,
                   identity_subject = p_subject
             WHERE b.parent_id = v_anon_parent_id;

            SELECT p.id
              INTO v_profile_id
              FROM wonderwilds.profiles p
             WHERE p.parent_id = v_anon_parent_id
             ORDER BY p.created_at, p.id
             LIMIT 1;

            IF v_profile_id IS NULL THEN
                INSERT INTO wonderwilds.profiles(parent_id, ability_band)
                VALUES (v_anon_parent_id, 'growing')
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
                v_anon_parent_id,
                p_expires_at,
                p_reauthenticated_at
            );

            UPDATE wonderwilds.sessions
               SET revoked_at = now()
             WHERE token_digest = p_previous_token_digest
               AND revoked_at IS NULL;

            RETURN QUERY SELECT v_anon_parent_id, v_profile_id;
            RETURN;
        EXCEPTION WHEN unique_violation THEN
            -- Concurrent login created the external binding first; fall through
            -- to normal verified login below.
        END;
    END IF;

    IF p_previous_token_digest IS NOT NULL THEN
        UPDATE wonderwilds.sessions
           SET revoked_at = now()
         WHERE token_digest = p_previous_token_digest
           AND revoked_at IS NULL;
    END IF;

    RETURN QUERY
    SELECT l.parent_id, l.profile_id
      FROM wonderwilds.complete_verified_login(
          p_issuer,
          p_subject,
          p_token_digest,
          p_csrf_digest,
          p_expires_at,
          p_reauthenticated_at
      ) l;
END;
$$;

REVOKE ALL ON FUNCTION wonderwilds.lookup_session_context_with_issuer(bytea) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.upgrade_anonymous_to_verified_login(bytea, text, text, bytea, bytea, timestamptz, timestamptz) FROM PUBLIC;

DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        GRANT EXECUTE ON FUNCTION wonderwilds.lookup_session_context_with_issuer(bytea) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.upgrade_anonymous_to_verified_login(bytea, text, text, bytea, bytea, timestamptz, timestamptz) TO ww_demo_runtime;
    END IF;
END $$;

COMMIT;
