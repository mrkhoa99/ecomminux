-- A device on which a staff member has signed in before. It counts its wrong answers for itself, so that strangers who guess cannot
-- keep it out. Whoever adds one holds the lock of the login.
CREATE TABLE device (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    caller_id   bigint NOT NULL REFERENCES caller,
    -- SHA-256 of the text that the device keeps.
    fingerprint bytea NOT NULL UNIQUE,
    failures    integer NOT NULL DEFAULT 0,
    failed_at   timestamptz,
    used_at     timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX ON device (caller_id);
CREATE INDEX ON device (used_at);

-- Wrong answers to the step count for this device.
ALTER TABLE open_step ADD COLUMN device_id bigint REFERENCES device ON DELETE CASCADE;
CREATE INDEX ON open_step (device_id);
