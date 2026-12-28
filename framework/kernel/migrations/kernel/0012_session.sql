-- Customers who are signed in. The module that signs them in has their accounts.
CREATE TABLE session (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    customer_id bigint NOT NULL,
    -- SHA-256 of the text. The text itself is not saved.
    fingerprint bytea NOT NULL UNIQUE,
    expires_at  timestamptz NOT NULL
);
CREATE INDEX ON session (customer_id);
CREATE INDEX ON session (expires_at);
