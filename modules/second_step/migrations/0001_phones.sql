-- One row for each staff member who has ever begun a setup. Whoever checks a code locks it.
CREATE TABLE phone (
    -- The ID in the module access.
    staff_id   bigint PRIMARY KEY,
    -- Encrypted. Null if no phone counts.
    secret     bytea,
    -- The 30 seconds of the last used code, counted from 1970. Only later ones count.
    last_step  bigint NOT NULL DEFAULT 0,
    -- A phone that waits for its first code.
    new_secret bytea,
    new_until  timestamptz,
    CHECK ((new_secret IS NULL) = (new_until IS NULL))
);

-- For somebody who has lost the phone. Each one works once.
CREATE TABLE spare_code (
    staff_id    bigint NOT NULL REFERENCES phone,
    -- SHA-256 of the text.
    fingerprint bytea NOT NULL,
    -- Belongs to the phone that waits.
    is_new      boolean NOT NULL,
    PRIMARY KEY (staff_id, fingerprint)
);
