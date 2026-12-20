-- Later migrations grant their runtime permissions when this role exists.
-- Supply the grants for the initial migrations, which predate that convention.
BEGIN;
GRANT USAGE ON SCHEMA wonderwilds TO ww_demo_runtime;
GRANT SELECT ON wonderwilds.parents, wonderwilds.sessions TO ww_demo_runtime;
GRANT SELECT, INSERT, DELETE ON wonderwilds.profiles TO ww_demo_runtime;
GRANT UPDATE (revision) ON wonderwilds.profiles TO ww_demo_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE ON
    wonderwilds.progress,
    wonderwilds.learning_events,
    wonderwilds.consent_records,
    wonderwilds.export_jobs,
    wonderwilds.profile_cache,
    wonderwilds.game_events,
    wonderwilds.reward_grants,
    wonderwilds.game_outbox,
    wonderwilds.story_progress,
    wonderwilds.story_command_receipts,
    wonderwilds.story_mission_plans,
    wonderwilds.story_history_bases
    TO ww_demo_runtime;
GRANT SELECT, INSERT, UPDATE ON wonderwilds.household_command_windows TO ww_demo_runtime;
GRANT SELECT, INSERT ON wonderwilds.deletion_tombstones, wonderwilds.deletion_outbox TO ww_demo_runtime;
GRANT EXECUTE ON FUNCTION
    wonderwilds.current_parent(),
    wonderwilds.delete_profile(uuid),
    wonderwilds.export_profile(uuid),
    wonderwilds.export_profile_v4(uuid),
    wonderwilds.export_profile_v5(uuid),
    wonderwilds.export_profile_v7(uuid),
    wonderwilds.export_profile_v8(uuid),
    wonderwilds.export_profile_v9(uuid),
    wonderwilds.export_profile_v10(uuid),
    wonderwilds.export_profile_v11(uuid),
    wonderwilds.export_profile_v12(uuid)
    TO ww_demo_runtime;

GRANT USAGE ON SCHEMA wonderwilds TO ww_deletion_worker;
GRANT SELECT, UPDATE (completed_at) ON wonderwilds.deletion_outbox TO ww_deletion_worker;
COMMIT;
