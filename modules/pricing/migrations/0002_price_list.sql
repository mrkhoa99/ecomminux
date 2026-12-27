-- Since when a price is as it is. Prices from before this migration are known from now on.
ALTER TABLE base_price ADD COLUMN since timestamptz NOT NULL DEFAULT clock_timestamp();

CREATE TABLE price_list (
    id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Of the catalog. It never changes.
    market_id bigint NOT NULL,
    name      text NOT NULL,
    -- Null for a draft.
    starts_at timestamptz,
    -- The first moment when it does not count any more. Null for no end.
    ends_at   timestamptz,
    version   bigint NOT NULL DEFAULT 1,
    -- When the list began to be as it is. A running list that goes on after an edit keeps it.
    since     timestamptz NOT NULL,
    CHECK (ends_at > starts_at)
);

-- A price counts from the latest of its own `since`, the `since` of its list and `starts_at`, until `ends_at`.
CREATE TABLE list_price (
    list_id    bigint NOT NULL REFERENCES price_list,
    variant_id bigint NOT NULL,
    -- From this many pieces on.
    quantity   integer NOT NULL CHECK (quantity BETWEEN 1 AND 1000000),
    micros     bigint NOT NULL CHECK (micros BETWEEN 0 AND 1000000000000000000),
    currency   text NOT NULL,
    version    bigint NOT NULL DEFAULT nextval('price_version'),
    since      timestamptz NOT NULL,
    PRIMARY KEY (list_id, variant_id, quantity)
);

-- Has all that a price needs, because the prices of a variant are in as many places as there are lists.
CREATE INDEX list_price_variant ON list_price (variant_id, quantity) INCLUDE (list_id, micros, currency, since);

-- Prices for one piece that counted once, and have changed since. Rows are only added.
CREATE TABLE past_price (
    variant_id    bigint NOT NULL,
    market_id     bigint NOT NULL,
    micros        bigint NOT NULL,
    currency      text NOT NULL,
    counted_from  timestamptz NOT NULL,
    counted_until timestamptz NOT NULL,
    CHECK (counted_from < counted_until)
);

CREATE INDEX past_price_variant ON past_price (variant_id, market_id, counted_until);
