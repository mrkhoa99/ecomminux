-- Version 3 of the index: prices, with the times in which they count. So a sale begins and ends without
-- any work at that moment.

-- What a product costs. For each market with a channel that offers it, there is one row for every moment.
CREATE TABLE price (
    slot       smallint NOT NULL,
    product_id bigint NOT NULL,
    market_id  bigint NOT NULL,
    -- From the start on, until before the end.
    starts_at  timestamptz NOT NULL,
    ends_at    timestamptz NOT NULL,
    -- The lowest one of its variants for one piece, in millionths. Null if there is none.
    micros     bigint,
    -- That of its dearest variant. A filter for prices leaves out most products with it.
    highest    bigint,
    PRIMARY KEY (slot, product_id, market_id, starts_at)
) PARTITION BY LIST (slot);
CREATE TABLE price_0 PARTITION OF price FOR VALUES IN (0);
CREATE TABLE price_1 PARTITION OF price FOR VALUES IN (1);

CREATE INDEX price_lowest ON price (market_id, micros, product_id);
CREATE INDEX price_highest ON price (market_id, micros DESC NULLS LAST, product_id);

-- The same for each variant for sale. Without a row, it has no price.
CREATE TABLE variant_price (
    slot       smallint NOT NULL,
    product_id bigint NOT NULL,
    variant_id bigint NOT NULL,
    market_id  bigint NOT NULL,
    starts_at  timestamptz NOT NULL,
    ends_at    timestamptz NOT NULL,
    micros     bigint,
    PRIMARY KEY (slot, product_id, variant_id, market_id, starts_at)
) PARTITION BY LIST (slot);
CREATE TABLE variant_price_0 PARTITION OF variant_price FOR VALUES IN (0);
CREATE TABLE variant_price_1 PARTITION OF variant_price FOR VALUES IN (1);

-- When does the next price change?
CREATE INDEX variant_price_next ON variant_price (market_id, ends_at) WHERE ends_at < 'infinity';
