ALTER TABLE purchase
    DROP CONSTRAINT purchase_state_check,
    ADD COLUMN cancel_reason text CHECK (cancel_reason IN ('payment_declined')),
    -- Null while it is pending.
    ADD COLUMN finished_at timestamptz,
    ADD CONSTRAINT purchase_state CHECK (state IN ('pending', 'confirmed', 'cancelled')),
    ADD CONSTRAINT purchase_cancelled CHECK ((state = 'cancelled') = (cancel_reason IS NOT NULL)),
    ADD CONSTRAINT purchase_finished CHECK ((state = 'pending') = (finished_at IS NULL));

-- For the result of a payment. Finished orders do not need it.
CREATE INDEX purchase_pending ON purchase (payment_id) WHERE state = 'pending';
