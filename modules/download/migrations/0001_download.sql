CREATE TABLE variant (
    -- Of the catalog.
    variant_id bigint PRIMARY KEY,
    version    bigint NOT NULL
);

-- What buyers get now, also those who have bought before.
CREATE TABLE file (
    -- Of the kernel. A file belongs to one variant only, because downloads are counted for each file.
    file_id    bigint PRIMARY KEY,
    variant_id bigint NOT NULL REFERENCES variant,
    place      bigint NOT NULL
);

CREATE INDEX file_variant ON file (variant_id, place);

-- Old limits stay, because an order keeps those from the time when it was placed.
CREATE TABLE limits (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    variant_id bigint NOT NULL REFERENCES variant,
    set_at     timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- For each file and each piece. Null means no limit.
    downloads  integer CHECK (downloads > 0),
    days       integer CHECK (days > 0)
);

CREATE INDEX limits_variant ON limits (variant_id, set_at);

-- A download that was started. It is counted once, and can be continued until `open_until`.
CREATE TABLE start (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Of `sales`.
    order_id   bigint NOT NULL,
    file_id    bigint NOT NULL,
    -- The buyer.
    owner      text NOT NULL,
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    open_until timestamptz NOT NULL
);

CREATE INDEX start_order ON start (order_id, file_id);
CREATE INDEX start_owner ON start (file_id, owner, open_until);

-- Staff let the limits of an order begin again.
CREATE TABLE renewal (
    order_id   bigint PRIMARY KEY,
    renewed_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
