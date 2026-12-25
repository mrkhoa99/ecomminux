-- Never deleted, so an ID is never used again for someone else.
CREATE TABLE caller (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind       text NOT NULL CHECK (kind IN ('staff', 'app', 'agent')),
    name       text NOT NULL,
    active     boolean NOT NULL DEFAULT true,
    works_for  bigint REFERENCES caller,
    expires_at timestamptz,
    CHECK ((kind = 'agent') = (works_for IS NOT NULL)),
    CHECK ((kind = 'agent') = (expires_at IS NOT NULL))
);

CREATE TABLE role (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name    text NOT NULL,
    -- Has every permission, including those of modules added later.
    owner   boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX role_name ON role (lower(name));
CREATE UNIQUE INDEX role_one_owner ON role (owner) WHERE owner;
INSERT INTO role (name, owner) VALUES ('Owner', true);

CREATE TABLE role_permission (
    role_id    bigint NOT NULL REFERENCES role ON DELETE CASCADE,
    -- No foreign key: when a module is removed, its permissions stay in the roles and allow nothing.
    permission text NOT NULL,
    PRIMARY KEY (role_id, permission)
);

CREATE TABLE caller_role (
    caller_id bigint NOT NULL REFERENCES caller,
    role_id   bigint NOT NULL REFERENCES role ON DELETE CASCADE,
    PRIMARY KEY (caller_id, role_id)
);
CREATE INDEX ON caller_role (role_id);

CREATE TABLE access_key (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    caller_id    bigint NOT NULL REFERENCES caller,
    -- SHA-256 of the key. The key itself is not saved.
    fingerprint  bytea NOT NULL UNIQUE,
    created_at   timestamptz NOT NULL DEFAULT clock_timestamp(),
    expires_at   timestamptz,
    cancelled_at timestamptz
);
CREATE INDEX ON access_key (caller_id);

-- What the modules declare, saved at each start.
CREATE TABLE permission (
    name        text PRIMARY KEY,
    description text NOT NULL
);
