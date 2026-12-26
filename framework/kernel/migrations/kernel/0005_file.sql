-- One row for each file. The bytes are in the file storage, under `key`. A row is saved before the first
-- byte is sent, and removed after the bytes are gone, so there are never bytes that nobody knows.
CREATE TABLE file (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Random, because it is also the address.
    key          text NOT NULL UNIQUE CHECK (key ~ '^[0-9a-f]{32}$'),
    -- Such as `people.photo`.
    kind         text NOT NULL,
    -- Such as `agent 12`.
    sender       text NOT NULL,
    -- Only for people.
    name         text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 255),
    state        text NOT NULL DEFAULT 'sending' CHECK (state IN ('sending', 'sent', 'removing')),
    -- S3 keeps the parts of an unfinished upload until somebody cancels it with this ID.
    upload       text,
    type         text,
    size         bigint CHECK (size BETWEEN 1 AND 1073741824),
    -- SHA-256.
    fingerprint  bytea CHECK (octet_length(fingerprint) = 32),
    uses         integer NOT NULL DEFAULT 0 CHECK (uses >= 0),
    was_used     boolean NOT NULL DEFAULT false,
    unused_since timestamptz DEFAULT clock_timestamp(),
    CHECK (state <> 'sent' OR (type IS NOT NULL AND size IS NOT NULL AND fingerprint IS NOT NULL)),
    CHECK (uses = 0 OR (state = 'sent' AND was_used)),
    CHECK ((uses = 0) = (unused_since IS NOT NULL))
);
CREATE INDEX ON file (unused_since) WHERE unused_since IS NOT NULL;
