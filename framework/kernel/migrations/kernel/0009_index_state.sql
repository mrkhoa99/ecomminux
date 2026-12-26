-- How far each index is. The module of an index has its records twice, in the places 0 and 1.
CREATE TABLE index_state (
    id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Such as `search.products`.
    name             text NOT NULL UNIQUE,
    -- The place that is complete. Empty before the first time.
    slot             smallint CHECK (slot IN (0, 1)),
    version          integer,
    switched_at      timestamptz,
    -- The other place, while it is being filled.
    building         smallint CHECK (building IN (0, 1)),
    building_version integer,
    began_at         timestamptz,
    -- The last record that the rebuild has written, and how many there were.
    after_id         bigint NOT NULL DEFAULT 0,
    written          bigint NOT NULL DEFAULT 0,
    -- An operator has asked for a rebuild.
    wanted           boolean NOT NULL DEFAULT false,
    -- Goes up when a worker takes the index, so that the one before cannot write any more.
    worker           bigint NOT NULL DEFAULT 0,
    CHECK (building <> slot),
    CHECK (num_nulls(slot, version, switched_at) IN (0, 3)),
    CHECK (num_nulls(building, building_version, began_at) IN (0, 3))
);
