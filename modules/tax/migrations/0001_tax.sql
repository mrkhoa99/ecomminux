CREATE TABLE country (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version  bigint NOT NULL DEFAULT 1,
    -- With two letters, such as FR.
    country  text NOT NULL CONSTRAINT country_once UNIQUE,
    -- One place in each list for each rate.
    classes  text[] NOT NULL,
    -- In millionths. 20% is 200000.
    percents bigint[] NOT NULL,
    -- In microseconds since 1970. Null for always.
    starts   bigint[] NOT NULL,
    CHECK (cardinality(classes) > 0 AND cardinality(classes) = cardinality(percents)
        AND cardinality(classes) = cardinality(starts)),
    CHECK (0 <= ALL (percents) AND 1000000 >= ALL (percents))
);

CREATE TABLE market (
    -- Of the catalog.
    market_id          bigint PRIMARY KEY,
    version            bigint NOT NULL DEFAULT 1,
    prices_include_tax boolean NOT NULL,
    -- Null: shipping has the rates of the goods, in proportion to their value.
    shipping_class     text
);

CREATE TABLE product (
    -- Of the catalog.
    product_id bigint PRIMARY KEY,
    -- A product that is not here is standard.
    class      text NOT NULL CHECK (class <> 'standard')
);
