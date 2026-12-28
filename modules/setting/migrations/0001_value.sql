-- One counter for all rows, so that a value that is reset and set again never has an old version.
CREATE SEQUENCE value_version;

-- What staff have changed. A setting without a row has its default.
CREATE TABLE value (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text NOT NULL,
    -- Such as `catalog.channel` and 1. Without both, the value counts for the whole shop.
    place_kind text,
    place_id   bigint,
    value      text,
    -- A secret, encrypted with a key that only the environment has.
    sealed     bytea,
    version    bigint NOT NULL DEFAULT nextval('value_version'),
    CHECK ((place_kind IS NULL) = (place_id IS NULL)),
    CHECK (num_nonnulls(value, sealed) = 1),
    CONSTRAINT value_place UNIQUE NULLS NOT DISTINCT (name, place_kind, place_id)
);
