BEGIN;

CREATE INDEX IF NOT EXISTS deletion_outbox_pending
    ON wonderwilds.deletion_outbox (id)
    WHERE completed_at IS NULL;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_deletion_worker') THEN
        GRANT USAGE ON SCHEMA wonderwilds TO ww_deletion_worker;
        GRANT SELECT, UPDATE (completed_at) ON wonderwilds.deletion_outbox TO ww_deletion_worker;
    END IF;
END $$;

COMMIT;
