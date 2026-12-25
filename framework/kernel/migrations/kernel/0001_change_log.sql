CREATE TABLE change (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Decides who can see the entry. IDs alone do not follow the order in which commands are saved.
    transaction xid8 NOT NULL DEFAULT pg_current_xact_id(),
    kind        text NOT NULL,
    record_id   bigint NOT NULL,
    action      text NOT NULL,
    saved_at    timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX ON change (transaction);

CREATE TABLE reader (
    name    text PRIMARY KEY,
    -- Empty means every kind.
    kinds   text[] NOT NULL,
    state   text NOT NULL CHECK (state IN ('must_rebuild', 'rebuilding', 'following')),
    -- Everything in this snapshot is finished.
    done    pg_snapshot NOT NULL,
    -- The part being read now: entries in `until` and not in `done`, finished up to `last_id`.
    until   pg_snapshot,
    last_id bigint NOT NULL DEFAULT 0,
    -- Goes up with every move, so a copy that lost its place cannot move the reader.
    moves   bigint NOT NULL DEFAULT 0
);

-- Transaction IDs belong to one server. After a restore on another one, the log is useless.
CREATE TABLE server (
    identity bigint NOT NULL
);
INSERT INTO server SELECT system_identifier FROM pg_control_system();
