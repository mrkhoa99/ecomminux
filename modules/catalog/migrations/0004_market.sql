CREATE TABLE market (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The code and the currency never change, because prices and orders will rely on them.
    code       text NOT NULL CONSTRAINT market_code UNIQUE,
    name       text NOT NULL,
    currency   text NOT NULL,
    -- A country is in at most one market. The code checks this, see `market::store::lock`.
    countries  text[] NOT NULL,
    -- Decides for products without a setting.
    offers_all boolean NOT NULL,
    open       boolean NOT NULL,
    version    bigint NOT NULL DEFAULT 1
);

CREATE TABLE channel (
    id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    market_id bigint NOT NULL REFERENCES market,
    code      text NOT NULL CONSTRAINT channel_code UNIQUE,
    name      text NOT NULL,
    open      boolean NOT NULL,
    version   bigint NOT NULL DEFAULT 1
);

CREATE INDEX channel_market ON channel (market_id);

-- Only the exceptions. The order is: channel, market, `offers_all`.
CREATE TABLE market_product (
    market_id  bigint NOT NULL REFERENCES market,
    product_id bigint NOT NULL REFERENCES product,
    offered    boolean NOT NULL,
    PRIMARY KEY (product_id, market_id)
);

CREATE TABLE channel_product (
    channel_id bigint NOT NULL REFERENCES channel,
    product_id bigint NOT NULL REFERENCES product,
    offered    boolean NOT NULL,
    PRIMARY KEY (product_id, channel_id)
);
