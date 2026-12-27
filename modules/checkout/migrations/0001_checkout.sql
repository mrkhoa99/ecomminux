-- What a buyer has chosen for the cart in a channel.
CREATE TABLE choice (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The caller as text, as in the cart. It has only the fingerprint of a visitor.
    owner      text NOT NULL,
    -- Of the catalog.
    channel_id bigint NOT NULL,
    country    text,
    -- As the buyer has entered it.
    postcode   text,
    -- The code of a shipping method. Perhaps it is not offered any more.
    method     text,
    -- Coupon codes in large letters. Perhaps they do not exist.
    codes      text[] NOT NULL DEFAULT '{}',
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT choice_owner UNIQUE (owner, channel_id)
);

-- For the old ones, which are deleted.
CREATE INDEX choice_changed ON choice (changed_at);
