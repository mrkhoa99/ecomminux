CREATE TABLE method (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version        bigint NOT NULL DEFAULT 1,
    -- Of the catalog. These three never change.
    market_id      bigint NOT NULL,
    currency       text NOT NULL,
    code           text NOT NULL,
    name           text NOT NULL,
    active         boolean NOT NULL,
    -- Empty for all countries of the market.
    countries      text[] NOT NULL,
    -- How a postcode begins, in large letters without spaces and hyphens.
    only_postcodes text[] NOT NULL,
    not_postcodes  text[] NOT NULL,
    -- Amounts are in the smallest unit of the currency.
    free_from      bigint CHECK (free_from > 0),
    -- In grams, from light to heavy. The last one is null for any weight. Each has its price.
    limits         bigint[] NOT NULL,
    prices         bigint[] NOT NULL,
    CHECK (cardinality(limits) = cardinality(prices) AND cardinality(limits) > 0),
    CHECK (0 <= ALL (prices)),
    CONSTRAINT method_code UNIQUE (market_id, code)
);

CREATE TABLE weight (
    -- Of the catalog.
    variant_id bigint PRIMARY KEY,
    grams      bigint NOT NULL CHECK (grams BETWEEN 1 AND 1000000000)
);
