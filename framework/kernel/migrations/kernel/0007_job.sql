-- Work that a command left behind. A row is saved with the command, and deleted when the work is done.
CREATE TABLE job (
    -- Stays the same in every attempt.
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Such as `catalog.make_sizes`.
    kind     text NOT NULL,
    input    jsonb NOT NULL,
    state    text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'running', 'given_up')),
    -- Grows each time a worker takes the job. With the ID, it proves that a worker still has it.
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    -- When any worker may take it. While it runs, this is when its worker loses it.
    next_at  timestamptz NOT NULL DEFAULT now(),
    added_at timestamptz NOT NULL DEFAULT now(),
    -- Why the last attempt failed.
    error    text
);
CREATE INDEX ON job (kind, next_at, id) WHERE state <> 'given_up';
CREATE INDEX ON job (id) WHERE state = 'given_up';
