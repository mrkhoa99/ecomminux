-- One row for each command that ran. Never updated.
CREATE TABLE audit (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    ended_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    command  text NOT NULL,
    -- Such as `agent 12`. No foreign key, because it can be a visitor or the system.
    caller   text NOT NULL,
    -- The staff member who ran it, or the one that the agent works for.
    staff_id bigint,
    -- `saved`, `repeated` or the kind of error.
    result   text NOT NULL,
    -- The permission that was missing.
    missing  text CHECK (missing IS NULL OR result = 'not_allowed'),
    -- How many records changed.
    changes  bigint NOT NULL
);
-- One for each filter, in the order in which entries are shown.
CREATE INDEX ON audit (ended_at, id);
CREATE INDEX ON audit (caller, ended_at, id);
CREATE INDEX ON audit (staff_id, ended_at, id);
CREATE INDEX ON audit (command, ended_at, id);
CREATE INDEX ON audit (result, ended_at, id);

-- A copy of what the command added to `change`, which is emptied much sooner.
CREATE TABLE audit_change (
    audit_id  bigint NOT NULL REFERENCES audit ON DELETE CASCADE,
    position  bigint NOT NULL,
    kind      text NOT NULL,
    record_id bigint NOT NULL,
    action    text NOT NULL,
    PRIMARY KEY (audit_id, position)
);
CREATE INDEX ON audit_change (kind, record_id, audit_id);
