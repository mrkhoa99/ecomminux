-- It never changes, so that a promotion for some buyers cannot become one for all by accident.
ALTER TABLE promotion ADD COLUMN needs_code boolean NOT NULL DEFAULT false;

CREATE TABLE coupon (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Changes with an edit, not with a use.
    version      bigint NOT NULL DEFAULT 1,
    promotion_id bigint NOT NULL REFERENCES promotion,
    -- That of the promotion, so that a code can be unique in it.
    market_id    bigint NOT NULL,
    -- In large letters.
    code         text NOT NULL,
    -- In how many orders it can be used. Null for no limit.
    uses         bigint CHECK (uses > 0),
    -- The number of its rows in `coupon_use`. It can be above `uses` after staff have lowered that.
    used         bigint NOT NULL DEFAULT 0 CHECK (used >= 0),
    stopped      boolean NOT NULL DEFAULT false,
    CONSTRAINT coupon_code UNIQUE (market_id, code)
);

CREATE INDEX coupon_promotion ON coupon (promotion_id, id);

-- Whoever adds or removes a row holds the lock of the coupon.
CREATE TABLE coupon_use (
    -- First, because an order asks for all of its codes.
    order_id  bigint NOT NULL,
    coupon_id bigint NOT NULL REFERENCES coupon,
    used_at   timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (order_id, coupon_id)
);
