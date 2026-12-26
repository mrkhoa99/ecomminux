-- The tags that commands have cleared. Each copy of the program reads them, and forgets the answers with these tags.
CREATE TABLE cache_clear (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Decides who can see it, as in the change log.
    transaction xid8 NOT NULL DEFAULT pg_current_xact_id(),
    tags        text[] NOT NULL
);
CREATE INDEX ON cache_clear (transaction);

-- How often old clears were removed. A copy that finds two new removals may have missed some of them.
CREATE TABLE cache_removal (
    number bigint NOT NULL,
    -- The next removal takes what was visible in it.
    seen   pg_snapshot NOT NULL,
    at     timestamptz NOT NULL
);
INSERT INTO cache_removal VALUES (0, pg_current_snapshot(), clock_timestamp());
