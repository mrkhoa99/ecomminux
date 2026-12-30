-- A customer wants another email address. Whoever adds or closes one holds the lock of the account.
CREATE TABLE email_change (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES account,
    -- Of the catalog. The messages are about this website.
    channel_id  bigint NOT NULL,
    -- The new address, and the one that gets the warning. Both in small letters.
    email       text NOT NULL,
    old_email   text NOT NULL,
    asked_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- False if it was used, or if a newer one or a new password has replaced it. The row stays for the warning and for the limits.
    open        boolean NOT NULL DEFAULT true,
    -- SHA-256 of the code. Null until the job has made it.
    fingerprint bytea UNIQUE,
    expires_at  timestamptz,
    CHECK ((fingerprint IS NULL) = (expires_at IS NULL)),
    CHECK (open OR fingerprint IS NULL)
);
CREATE INDEX ON email_change (account_id);
-- For the limit of messages to one address.
CREATE INDEX ON email_change (email, asked_at);
-- For the old ones, which are deleted.
CREATE INDEX ON email_change (asked_at);
