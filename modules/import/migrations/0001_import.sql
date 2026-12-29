-- An address that is loaded again and again.
CREATE TABLE import.saved (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name     text NOT NULL,
    load     text NOT NULL,
    fields   jsonb NOT NULL,
    -- Encrypted, because it can have a password in it.
    address  bytea NOT NULL,
    machine  text NOT NULL,
    nightly  boolean NOT NULL,
    -- It runs with the permissions of this caller.
    caller   text NOT NULL,
    version  bigint NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX saved_name ON import.saved (lower(name));

-- One file that is loaded once.
CREATE TABLE import.import (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    saved      bigint REFERENCES import.saved ON DELETE SET NULL,
    load       text NOT NULL,
    fields     jsonb NOT NULL,
    caller     text NOT NULL,
    -- Until it is fetched. Encrypted.
    address    bytea,
    -- A use of this file is counted until the import ends.
    file       bigint,
    state      text NOT NULL DEFAULT 'waiting'
        CHECK (state IN ('waiting', 'fetching', 'running', 'done', 'cancelled', 'failed')),
    cancel     boolean NOT NULL DEFAULT false,
    -- The last line that is done, and how much of the file.
    line       integer NOT NULL DEFAULT 0,
    percent    smallint NOT NULL DEFAULT 0,
    added      integer NOT NULL DEFAULT 0,
    changed    integer NOT NULL DEFAULT 0,
    unchanged  integer NOT NULL DEFAULT 0,
    refused    integer NOT NULL DEFAULT 0,
    code       text,
    reason     text,
    -- In the table of jobs, where it can be gone.
    job        bigint,
    created_at timestamptz NOT NULL DEFAULT now(),
    began_at   timestamptz,
    moved_at   timestamptz,
    ended_at   timestamptz
);
-- One at a time of each kind.
CREATE UNIQUE INDEX import_active ON import.import (load) WHERE state IN ('fetching', 'running');
CREATE INDEX import_waiting ON import.import (load, id) WHERE state = 'waiting';
-- A saved one is never there twice.
CREATE UNIQUE INDEX import_saved ON import.import (saved) WHERE ended_at IS NULL;
CREATE INDEX import_all_of_saved ON import.import (saved);
CREATE INDEX import_ended ON import.import (ended_at);

-- What a line has added or changed. Saved together with it, and removed as soon as import.line has passed it.
CREATE TABLE import.fresh (
    import bigint NOT NULL REFERENCES import.import ON DELETE CASCADE,
    line   integer NOT NULL,
    result text NOT NULL,
    PRIMARY KEY (import, line)
);

CREATE TABLE import.refused (
    import   bigint NOT NULL REFERENCES import.import ON DELETE CASCADE,
    line     integer NOT NULL,
    key      text,
    code     text NOT NULL,
    detail   text NOT NULL,
    problems jsonb,
    PRIMARY KEY (import, line)
);
