-- What a market offers.
CREATE TABLE market (
    -- Of the catalog.
    market_id bigint PRIMARY KEY,
    version   bigint NOT NULL DEFAULT 1,
    -- One place in each list for each method, in the order for buyers.
    providers text[] NOT NULL,
    names     text[] NOT NULL,
    CHECK (cardinality(providers) = cardinality(names))
);

CREATE TABLE payment (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- For the provider. A copy of the shop from a backup must not use the same one for another payment, so it is random.
    key        uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE,
    -- What it is for, such as `order.order/12`. Null for a trial.
    purpose    text,
    market_id  bigint NOT NULL,
    provider   text NOT NULL,
    test       boolean NOT NULL,
    minor      bigint NOT NULL CHECK (minor > 0),
    currency   text NOT NULL,
    token      text,
    state      text NOT NULL DEFAULT 'new'
        CHECK (state IN ('new', 'sent', 'waiting', 'approved', 'declined')),
    -- The name of the payment at the provider.
    reference  text,
    reason     text,
    -- Where the buyer confirms it.
    url        text,
    -- How often the provider was asked. It proves who has marked the payment as busy.
    tries      integer NOT NULL DEFAULT 0,
    -- Until then, somebody waits for an answer of the provider.
    busy_until timestamptz,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Only a lost request needs the token again.
    CHECK ((token IS NULL) = (state IN ('approved', 'declined'))),
    CHECK ((reason IS NOT NULL) = (state = 'declined')),
    CHECK (state <> 'approved' OR reference IS NOT NULL)
);

-- Nobody pays twice for the same thing.
CREATE UNIQUE INDEX payment_purpose ON payment (purpose) WHERE state <> 'declined';
-- Two payments with one reference would count the same money twice.
CREATE UNIQUE INDEX payment_reference ON payment (provider, reference);

-- What the test provider remembers.
CREATE TABLE test_payment (
    key      uuid PRIMARY KEY,
    token    text NOT NULL,
    minor    bigint NOT NULL,
    currency text NOT NULL
);
