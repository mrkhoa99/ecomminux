CREATE TABLE promotion (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version    bigint NOT NULL DEFAULT 1,
    -- Of the catalog. Both never change.
    market_id  bigint NOT NULL,
    currency   text NOT NULL,
    name       text NOT NULL,
    -- Null for a draft.
    starts_at  timestamptz,
    -- The first moment when it does not count any more. Null for no end.
    ends_at    timestamptz,
    -- In millionths. 10% is 100,000.
    percent    bigint CHECK (percent BETWEEN 1 AND 1000000),
    -- Amounts are in the smallest unit of the currency.
    amount     bigint CHECK (amount > 0),
    -- Of each `buy` + `free` pieces, `free` cost nothing.
    buy        integer CHECK (buy BETWEEN 1 AND 1000),
    free       integer CHECK (free BETWEEN 1 AND 1000),
    -- IDs of the catalog. A deleted category stays, so that the promotion is not for all products then.
    products   bigint[] NOT NULL,
    categories bigint[] NOT NULL,
    minimum    bigint CHECK (minimum > 0),
    most       bigint CHECK (most > 0),
    combines   boolean NOT NULL,
    CHECK (ends_at > starts_at),
    CHECK (num_nonnulls(percent, amount, buy) = 1),
    CHECK ((buy IS NULL) = (free IS NULL)),
    CHECK (amount IS NULL OR most IS NULL)
);

CREATE INDEX promotion_market ON promotion (market_id);
