CREATE TABLE request (
    caller      text NOT NULL,
    key         text NOT NULL,
    -- SHA-256 of the command's name and input. The input itself is not saved.
    fingerprint bytea NOT NULL,
    -- Empty only while the first copy of the request is running.
    answer      json,
    saved_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (caller, key)
);
CREATE INDEX ON request (saved_at);
