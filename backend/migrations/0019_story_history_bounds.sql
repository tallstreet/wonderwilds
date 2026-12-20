BEGIN;
-- Household-wide renewable command budget. Kinds are validated by the API so
-- new modes can share the table without a constraint migration.
CREATE TABLE wonderwilds.household_command_windows (
 parent_id uuid NOT NULL REFERENCES wonderwilds.parents(id) ON DELETE CASCADE,
 kind text NOT NULL CHECK(length(kind) BETWEEN 1 AND 32),
 window_minute bigint NOT NULL,
 commands integer NOT NULL CHECK(commands BETWEEN 1 AND 65536),
 PRIMARY KEY(parent_id,kind)
);
-- Verified story replay base. Receipts at or below its revision are compacted.
CREATE TABLE wonderwilds.story_history_bases (
 profile_id uuid PRIMARY KEY REFERENCES wonderwilds.profiles(id) ON DELETE CASCADE,
 revision bigint NOT NULL CHECK(revision BETWEEN 0 AND 1000000000),
 snapshot jsonb NOT NULL CHECK(jsonb_typeof(snapshot)='object' AND octet_length(snapshot::text)<=65536),
 digest text NOT NULL CHECK(length(digest)=64)
);
DO $$ BEGIN
 ALTER TABLE wonderwilds.household_command_windows ENABLE ROW LEVEL SECURITY;
 ALTER TABLE wonderwilds.household_command_windows FORCE ROW LEVEL SECURITY;
 CREATE POLICY household_owned ON wonderwilds.household_command_windows
  USING (parent_id=wonderwilds.current_parent())
  WITH CHECK (parent_id=wonderwilds.current_parent());
 ALTER TABLE wonderwilds.story_history_bases ENABLE ROW LEVEL SECURITY;
 ALTER TABLE wonderwilds.story_history_bases FORCE ROW LEVEL SECURITY;
 CREATE POLICY profile_owned ON wonderwilds.story_history_bases
  USING (EXISTS(SELECT 1 FROM wonderwilds.profiles p WHERE p.id=profile_id AND p.parent_id=wonderwilds.current_parent()))
  WITH CHECK (EXISTS(SELECT 1 FROM wonderwilds.profiles p WHERE p.id=profile_id AND p.parent_id=wonderwilds.current_parent()));
 REVOKE ALL ON wonderwilds.household_command_windows, wonderwilds.story_history_bases FROM PUBLIC;
 IF EXISTS(SELECT 1 FROM pg_roles WHERE rolname='ww_demo_runtime') THEN
  GRANT SELECT,INSERT,UPDATE ON wonderwilds.household_command_windows TO ww_demo_runtime;
  GRANT SELECT,INSERT,UPDATE ON wonderwilds.story_history_bases TO ww_demo_runtime;
 END IF;
END $$;
ALTER FUNCTION wonderwilds.export_profile(uuid) RENAME TO export_profile_v12;
CREATE FUNCTION wonderwilds.export_profile(target uuid) RETURNS jsonb LANGUAGE plpgsql AS $$
DECLARE result jsonb; BEGIN
 result:=wonderwilds.export_profile_v12(target);
 RETURN result || jsonb_build_object(
  'storyHistoryBase',
  coalesce((SELECT jsonb_build_object('revision',revision,'snapshot',snapshot) FROM wonderwilds.story_history_bases WHERE profile_id=target),'{}'::jsonb)
 );
END $$;
COMMIT;
