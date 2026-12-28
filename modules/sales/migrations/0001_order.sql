-- Not called `order`, because that is a word of SQL.
CREATE TABLE purchase (
    id                 bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- For people, without hyphens. It is random, so that nobody learns how many orders there are.
    number             text NOT NULL CONSTRAINT purchase_number UNIQUE,
    -- The caller as text, as in the cart. It has only the fingerprint of a visitor.
    owner              text NOT NULL,
    -- Of the catalog.
    channel_id         bigint NOT NULL,
    market_id          bigint NOT NULL,
    state              text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending')),
    currency           text NOT NULL,
    goods              bigint NOT NULL,
    discount           bigint NOT NULL,
    -- Null if nothing is shipped.
    shipping           bigint,
    tax                bigint NOT NULL,
    total              bigint NOT NULL CHECK (total >= 0),
    prices_include_tax boolean NOT NULL,
    shipping_method    text,
    shipping_name      text,
    email              text NOT NULL,
    name               text NOT NULL,
    company            text,
    street             text NOT NULL,
    city               text NOT NULL,
    region             text,
    postcode           text,
    country            text NOT NULL,
    phone              text,
    -- Copies for reading, as the totals had them.
    discounts          jsonb NOT NULL,
    taxes              jsonb NOT NULL,
    -- Null if it costs nothing.
    payment_id         bigint,
    created_at         timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT purchase_adds_up CHECK (
        total = goods - discount + coalesce(shipping, 0) + CASE WHEN prices_include_tax THEN 0 ELSE tax END
    ),
    CHECK ((shipping IS NULL) = (shipping_method IS NULL)),
    CHECK ((shipping IS NULL) = (shipping_name IS NULL))
);

CREATE TABLE line (
    purchase_id bigint NOT NULL REFERENCES purchase,
    -- In the cart, from 0.
    place       integer NOT NULL,
    -- Of the catalog. Only the copies next to them are shown.
    product_id  bigint NOT NULL,
    variant_id  bigint NOT NULL,
    sku         text NOT NULL,
    name        text NOT NULL,
    options     jsonb NOT NULL,
    quantity    bigint NOT NULL CHECK (quantity > 0),
    total       bigint NOT NULL,
    discount    bigint NOT NULL CHECK (discount BETWEEN 0 AND total),
    tax         bigint NOT NULL,
    PRIMARY KEY (purchase_id, place)
);
