CREATE TABLE account (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- In small letters.
    email      text NOT NULL CONSTRAINT account_email UNIQUE,
    name       text NOT NULL,
    -- An Argon2id hash with its settings, so that they can change later.
    password   text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Wrong passwords in a row.
    failures   integer NOT NULL DEFAULT 0,
    failed_at  timestamptz
);

-- Whoever adds or uses a reset holds the lock of its account.
CREATE TABLE reset (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES account ON DELETE CASCADE,
    -- Of the catalog. The message is about this website.
    channel_id  bigint NOT NULL,
    asked_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- SHA-256 of the code. Null until the job has made it.
    fingerprint bytea UNIQUE,
    expires_at  timestamptz,
    CHECK ((fingerprint IS NULL) = (expires_at IS NULL))
);
CREATE INDEX ON reset (account_id);
-- For the old ones, which are deleted.
CREATE INDEX ON reset (asked_at);
