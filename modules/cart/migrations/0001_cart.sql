-- Whoever changes the lines of a cart holds the lock of its row.
CREATE TABLE cart (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The caller as text, such as `visitor 3f...`. It has only the fingerprint of a visitor.
    owner      text NOT NULL,
    -- Of the catalog.
    channel_id bigint NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT cart_owner UNIQUE (owner, channel_id)
);

-- For the old ones, which are deleted.
CREATE INDEX cart_changed ON cart (changed_at);

CREATE TABLE line (
    -- The order in which they were added.
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    cart_id    bigint NOT NULL REFERENCES cart ON DELETE CASCADE,
    -- Of the catalog.
    variant_id bigint NOT NULL,
    quantity   bigint NOT NULL CHECK (quantity BETWEEN 1 AND 100000),
    CONSTRAINT line_variant UNIQUE (cart_id, variant_id)
);
