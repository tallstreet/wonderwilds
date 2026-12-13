BEGIN;

ALTER TABLE wonderwilds.profiles
    ADD COLUMN display_name text CHECK (display_name IS NULL OR (char_length(btrim(display_name)) BETWEEN 1 AND 40));

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        GRANT UPDATE (display_name) ON wonderwilds.profiles TO ww_demo_runtime;
    END IF;
END $$;

COMMIT;
