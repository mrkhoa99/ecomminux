ALTER TABLE payment
    DROP CONSTRAINT payment_later,
    -- Since when the shop does not want the money.
    ADD COLUMN cancelled_at timestamptz,
    -- Whether money of a cancelled payment must still go back, or may still come.
    ADD COLUMN owes boolean NOT NULL DEFAULT false;
ALTER TABLE payment
    -- Cash can be declined now, because nobody collects it after the payment is cancelled.
    ADD CONSTRAINT payment_later CHECK (
        CASE later
            WHEN 'on_delivery' THEN state IN ('to_collect', 'received', 'declined')
            WHEN 'transfer' THEN state IN ('waiting', 'received', 'declined')
            ELSE state NOT IN ('to_collect', 'received')
        END
    ),
    ADD CONSTRAINT payment_owes CHECK (NOT owes OR cancelled_at IS NOT NULL);

-- For the list of staff.
CREATE INDEX payment_owed ON payment (id) WHERE owes;

ALTER TABLE move
    DROP CONSTRAINT move_kind_check,
    ADD CONSTRAINT move_kind CHECK (kind IN ('capture', 'refund', 'release'));

-- Held money is taken or let go, once.
DROP INDEX move_capture;
CREATE UNIQUE INDEX move_held ON move (payment_id) WHERE kind IN ('capture', 'release') AND state <> 'refused';
