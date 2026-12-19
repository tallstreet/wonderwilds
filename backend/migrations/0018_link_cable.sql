BEGIN;
CREATE TABLE wonderwilds.club_link_state (
 parent_id uuid PRIMARY KEY REFERENCES wonderwilds.parents(id) ON DELETE CASCADE,
 revision bigint NOT NULL CHECK(revision BETWEEN 1 AND 1000000000),
 swap_state jsonb CHECK(swap_state IS NULL OR (jsonb_typeof(swap_state)='object' AND octet_length(swap_state::text)<=16384)),
 relay_state jsonb CHECK(relay_state IS NULL OR (jsonb_typeof(relay_state)='object' AND octet_length(relay_state::text)<=16384)),
 relay_activities jsonb NOT NULL DEFAULT '{}'::jsonb CHECK(jsonb_typeof(relay_activities)='object' AND octet_length(relay_activities::text)<=32768)
);
CREATE TABLE wonderwilds.club_swap_receipts (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 parent_id uuid NOT NULL REFERENCES wonderwilds.parents(id) ON DELETE CASCADE,
 swap_id text NOT NULL CHECK(length(swap_id) BETWEEN 1 AND 120),
 profile_a uuid NOT NULL REFERENCES wonderwilds.profiles(id) ON DELETE CASCADE,
 profile_b uuid NOT NULL REFERENCES wonderwilds.profiles(id) ON DELETE CASCADE,
 offer_a jsonb NOT NULL CHECK(jsonb_typeof(offer_a)='object' AND octet_length(offer_a::text)<=1024),
 offer_b jsonb NOT NULL CHECK(jsonb_typeof(offer_b)='object' AND octet_length(offer_b::text)<=1024),
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(profile_a IS DISTINCT FROM profile_b),
 UNIQUE(parent_id, swap_id)
);
DO $$ DECLARE name text; BEGIN
 FOREACH name IN ARRAY ARRAY['club_link_state','club_swap_receipts'] LOOP
  EXECUTE format('ALTER TABLE wonderwilds.%I ENABLE ROW LEVEL SECURITY',name);
  EXECUTE format('ALTER TABLE wonderwilds.%I FORCE ROW LEVEL SECURITY',name);
  EXECUTE format('REVOKE ALL ON wonderwilds.%I FROM PUBLIC',name);
 END LOOP;
 CREATE POLICY household_owned ON wonderwilds.club_link_state
  USING (parent_id=wonderwilds.current_parent())
  WITH CHECK (parent_id=wonderwilds.current_parent());
 CREATE POLICY household_owned ON wonderwilds.club_swap_receipts
  USING (parent_id=wonderwilds.current_parent())
  WITH CHECK (
   parent_id=wonderwilds.current_parent()
   AND EXISTS(SELECT 1 FROM wonderwilds.profiles p WHERE p.id=profile_a AND p.parent_id=wonderwilds.current_parent())
   AND EXISTS(SELECT 1 FROM wonderwilds.profiles p WHERE p.id=profile_b AND p.parent_id=wonderwilds.current_parent())
  );
 IF EXISTS(SELECT 1 FROM pg_roles WHERE rolname='ww_demo_runtime') THEN
  GRANT SELECT,INSERT,UPDATE ON wonderwilds.club_link_state TO ww_demo_runtime;
  GRANT SELECT,INSERT ON wonderwilds.club_swap_receipts TO ww_demo_runtime;
 END IF;
END $$;
ALTER FUNCTION wonderwilds.export_profile(uuid) RENAME TO export_profile_v11;
CREATE FUNCTION wonderwilds.export_profile(target uuid) RETURNS jsonb LANGUAGE plpgsql AS $$
DECLARE result jsonb; BEGIN
 result:=wonderwilds.export_profile_v11(target);
 RETURN result || jsonb_build_object(
  'clubSwapReceipts',
  coalesce(
   (SELECT jsonb_agg(jsonb_build_object('swapId',swap_id,'profileA',profile_a,'profileB',profile_b,'offerA',offer_a,'offerB',offer_b,'recordedAt',recorded_at) ORDER BY recorded_at)
    FROM wonderwilds.club_swap_receipts
    WHERE profile_a=target OR profile_b=target),
   '[]'::jsonb
  )
 );
END $$;
COMMIT;
