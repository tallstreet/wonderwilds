BEGIN;
-- Campaign, Rescue Club and Link Cable commands share the renewable
-- per-profile minute budget already enforced for other command modes.
ALTER TABLE wonderwilds.command_windows DROP CONSTRAINT command_windows_kind_check;
ALTER TABLE wonderwilds.command_windows ADD CHECK(kind IN ('game','story','mission_learning','paired','campaign','club','link_cable'));
COMMIT;
