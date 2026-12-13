BEGIN;
ALTER TABLE wonderwilds.auth_states
    ADD COLUMN pending_age smallint CHECK (pending_age IS NULL OR (pending_age BETWEEN 4 AND 12));

CREATE FUNCTION wonderwilds.create_auth_state_with_age(
    p_state_digest bytea,
    p_expires_at timestamptz,
    p_pending_age smallint DEFAULT NULL
) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
BEGIN
    IF p_pending_age IS NOT NULL AND (p_pending_age < 4 OR p_pending_age > 12) THEN
        RAISE EXCEPTION 'invalid pending age' USING ERRCODE = '22023';
    END IF;
    DELETE FROM wonderwilds.auth_states WHERE expires_at <= now() OR consumed_at IS NOT NULL;
    INSERT INTO wonderwilds.auth_states(state_digest, expires_at, pending_age)
    VALUES (p_state_digest, p_expires_at, p_pending_age);
END;
$$;

CREATE FUNCTION wonderwilds.consume_auth_state_with_age(
    p_state_digest bytea
) RETURNS TABLE(consumed boolean, pending_age smallint)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = wonderwilds, pg_catalog
AS $$
DECLARE
    v_age smallint;
    v_count integer;
BEGIN
    UPDATE wonderwilds.auth_states a
       SET consumed_at = now()
     WHERE a.state_digest = p_state_digest
       AND a.consumed_at IS NULL
       AND a.expires_at > now()
     RETURNING a.pending_age INTO v_age;
    GET DIAGNOSTICS v_count = ROW_COUNT;
    IF v_count = 1 THEN
        RETURN QUERY SELECT true, v_age;
    ELSE
        RETURN QUERY SELECT false, NULL::smallint;
    END IF;
END;
$$;

REVOKE ALL ON FUNCTION wonderwilds.create_auth_state_with_age(bytea, timestamptz, smallint) FROM PUBLIC;
REVOKE ALL ON FUNCTION wonderwilds.consume_auth_state_with_age(bytea) FROM PUBLIC;

DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        GRANT EXECUTE ON FUNCTION wonderwilds.create_auth_state_with_age(bytea, timestamptz, smallint) TO ww_demo_runtime;
        GRANT EXECUTE ON FUNCTION wonderwilds.consume_auth_state_with_age(bytea) TO ww_demo_runtime;
    END IF;
END $$;
COMMIT;
