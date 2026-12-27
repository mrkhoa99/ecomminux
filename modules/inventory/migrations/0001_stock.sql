CREATE TABLE location (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version bigint NOT NULL DEFAULT 1,
    -- Files use it, so it never changes.
    code    text NOT NULL CONSTRAINT location_code UNIQUE,
    name    text NOT NULL
);

-- No row means that nobody has entered a level. That is not zero.
CREATE TABLE level (
    -- Of the catalog.
    variant_id  bigint NOT NULL,
    location_id bigint NOT NULL REFERENCES location,
    quantity    bigint NOT NULL CHECK (quantity BETWEEN 0 AND 1000000000),
    -- One higher with each change. It is 0 only inside the command that adds the row.
    version     bigint NOT NULL,
    PRIMARY KEY (variant_id, location_id)
);

CREATE INDEX level_location ON level (location_id, variant_id);

-- The history. Rows are only added, and their sum is the level.
CREATE TABLE stock_change (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    variant_id  bigint NOT NULL,
    location_id bigint NOT NULL REFERENCES location,
    change      bigint NOT NULL,
    -- The level after it.
    quantity    bigint NOT NULL,
    reason      text NOT NULL,
    note        text,
    changed_at  timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE INDEX stock_change_variant ON stock_change (variant_id, id);
