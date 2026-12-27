-- The sum of its rows in `reservation`. Whoever changes one of them holds the lock of the level.
-- It can be above `quantity`: staff must be able to save what is really on the shelf.
ALTER TABLE level ADD COLUMN reserved bigint NOT NULL DEFAULT 0 CHECK (reserved >= 0);

-- Of a parcel.
ALTER TABLE stock_change ADD COLUMN order_id bigint;

-- Pieces on the shelf that are held for an order, and are not shipped yet.
CREATE TABLE reservation (
    -- First, because an order asks for all of its rows.
    order_id    bigint NOT NULL,
    variant_id  bigint NOT NULL,
    location_id bigint NOT NULL,
    quantity    bigint NOT NULL CHECK (quantity > 0),
    PRIMARY KEY (order_id, variant_id, location_id),
    FOREIGN KEY (variant_id, location_id) REFERENCES level
);

CREATE INDEX reservation_level ON reservation (variant_id, location_id, order_id);

-- Where the orders of a market are sent from. No row means from nowhere.
CREATE TABLE market (
    -- Of the catalog.
    market_id bigint PRIMARY KEY,
    version   bigint NOT NULL DEFAULT 1,
    -- The first choice is first. Locations are never deleted.
    locations bigint[] NOT NULL
);
