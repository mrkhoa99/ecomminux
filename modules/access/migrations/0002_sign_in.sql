-- A staff member who can sign in. Those from before have no row, until somebody adds an address.
CREATE TABLE login (
    caller_id bigint PRIMARY KEY REFERENCES caller,
    -- In small letters.
    email     text NOT NULL CONSTRAINT login_email UNIQUE,
    -- An Argon2id hash with its settings. Null until the invitation was used.
    password  text,
    -- Wrong passwords and wrong answers to a step since the last sign-in.
    failures  integer NOT NULL DEFAULT 0,
    failed_at timestamptz
);

-- One device of a staff member. Whoever adds one holds the lock of the login.
CREATE TABLE session (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    caller_id   bigint NOT NULL REFERENCES caller,
    -- SHA-256 of the text.
    fingerprint bytea NOT NULL UNIQUE,
    expires_at  timestamptz NOT NULL
);
CREATE INDEX ON session (caller_id);
CREATE INDEX ON session (expires_at);

-- The password was right, but a step of another module is still open. It is no sign-in, and allows nothing.
CREATE TABLE open_step (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    caller_id   bigint NOT NULL REFERENCES caller,
    fingerprint bytea NOT NULL UNIQUE,
    step        text NOT NULL,
    -- The steps before this one.
    done        text[] NOT NULL,
    expires_at  timestamptz NOT NULL
);
CREATE INDEX ON open_step (caller_id);
CREATE INDEX ON open_step (expires_at);

-- For an invitation or a new password.
CREATE TABLE code (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    caller_id   bigint NOT NULL REFERENCES caller,
    kind        text NOT NULL CHECK (kind IN ('invitation', 'reset')),
    asked_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Null until the job has made the code.
    fingerprint bytea UNIQUE,
    expires_at  timestamptz,
    CHECK ((fingerprint IS NULL) = (expires_at IS NULL))
);
CREATE INDEX ON code (caller_id);
CREATE INDEX ON code (asked_at);
