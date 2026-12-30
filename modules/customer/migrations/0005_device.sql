-- A device on which a customer has signed in before. It counts its failures for itself, so that strangers who guess cannot
-- keep it out. Whoever adds one holds the lock of the account.
CREATE TABLE device (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES account,
    -- SHA-256 of the text that the device keeps.
    fingerprint bytea NOT NULL UNIQUE,
    failures    integer NOT NULL DEFAULT 0,
    failed_at   timestamptz,
    used_at     timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX ON device (account_id);
CREATE INDEX ON device (used_at);
