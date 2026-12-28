ALTER TABLE payment
    -- Whether the money must still be taken after `approved`. It was always taken at once before.
    ADD COLUMN holds_first boolean NOT NULL DEFAULT false;

-- Money that is taken or given back.
CREATE TABLE move (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- For the provider, in every request for this move.
    key        uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE,
    payment_id bigint NOT NULL REFERENCES payment (id),
    kind       text NOT NULL CHECK (kind IN ('capture', 'refund')),
    -- In the currency of the payment.
    minor      bigint NOT NULL CHECK (minor > 0),
    state      text NOT NULL DEFAULT 'new' CHECK (state IN ('new', 'sent', 'waiting', 'done', 'refused')),
    -- The name at the provider, or what staff have entered.
    reference  text,
    -- Why, for staff.
    note       text,
    -- How often the provider was asked. It proves who has marked the move as busy.
    tries      integer NOT NULL DEFAULT 0,
    -- Until then, somebody waits for an answer of the provider.
    busy_until timestamptz,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    changed_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE INDEX move_payment ON move (payment_id, id);
-- Money is taken once.
CREATE UNIQUE INDEX move_capture ON move (payment_id) WHERE kind = 'capture' AND state <> 'refused';
-- One reference for two moves would count the same money twice.
CREATE UNIQUE INDEX move_reference ON move (payment_id, reference);
