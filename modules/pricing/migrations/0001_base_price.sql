-- Never gives a number twice, so that a price that was removed and set again has another version.
CREATE SEQUENCE price_version;

-- No row means no price. That is not the same as a price of zero.
CREATE TABLE base_price (
    -- Both belong to the catalog, which never deletes them.
    variant_id bigint NOT NULL,
    market_id  bigint NOT NULL,
    -- Millionths of the currency, for one unit.
    micros     bigint NOT NULL CHECK (micros BETWEEN 0 AND 1000000000000000000),
    -- That of the market, which never changes.
    currency   text NOT NULL,
    version    bigint NOT NULL DEFAULT nextval('price_version'),
    PRIMARY KEY (variant_id, market_id)
);
