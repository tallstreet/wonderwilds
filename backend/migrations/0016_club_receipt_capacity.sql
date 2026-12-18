BEGIN;
-- The expanded Rescue Club journal (up to 100 missions and 12 steps per entry)
-- exceeds 64 KiB when stored as a ClubSnapshot command receipt.
-- Retain finite JSON limits, ownership/RLS, and the existing atomic receipt path.
ALTER TABLE wonderwilds.club_command_receipts
    DROP CONSTRAINT club_command_receipts_response_check,
    ADD CONSTRAINT club_command_receipts_response_check CHECK (
        jsonb_typeof(response) = 'object' AND octet_length(response::text) <= 262144
    );
COMMIT;
