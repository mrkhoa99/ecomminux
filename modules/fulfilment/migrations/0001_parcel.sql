CREATE TABLE parcel (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Of `sales` and `inventory`.
    order_id    bigint NOT NULL,
    location_id bigint NOT NULL,
    state       text NOT NULL DEFAULT 'sent' CHECK (state IN ('sent', 'returned')),
    -- Who brings it, and its number there.
    carrier     text,
    tracking    text,
    sent_at     timestamptz NOT NULL DEFAULT clock_timestamp(),
    returned_at timestamptz,
    CHECK ((state = 'returned') = (returned_at IS NOT NULL))
);

CREATE INDEX parcel_order ON parcel (order_id, id);

CREATE TABLE parcel_line (
    parcel_id  bigint NOT NULL REFERENCES parcel,
    -- Of the catalog.
    variant_id bigint NOT NULL,
    quantity   bigint NOT NULL CHECK (quantity > 0),
    PRIMARY KEY (parcel_id, variant_id)
);

-- Confirmed orders that still hold stock. Whoever changes a row holds the lock of the order.
CREATE TABLE open_order (
    order_id bigint PRIMARY KEY
);
