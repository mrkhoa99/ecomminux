-- One place for each method, as in the other lists. Null if the method does not have it.
ALTER TABLE market
    ADD COLUMN instructions text[],
    ADD COLUMN days integer[];
UPDATE market SET
    instructions = array_fill(NULL::text, ARRAY[cardinality(providers)]),
    days = array_fill(NULL::integer, ARRAY[cardinality(providers)]);
ALTER TABLE market
    ALTER COLUMN instructions SET NOT NULL,
    ALTER COLUMN days SET NOT NULL,
    ADD CHECK (cardinality(providers) = cardinality(instructions)),
    ADD CHECK (cardinality(providers) = cardinality(days));

ALTER TABLE payment
    DROP CONSTRAINT payment_state_check,
    -- The rule for the token. It has a new one below.
    DROP CONSTRAINT payment_check,
    -- Null if a company takes the money.
    ADD COLUMN later text CHECK (later IN ('on_delivery', 'transfer')),
    -- What the buyer has seen.
    ADD COLUMN instructions text,
    -- The end of the time for a transfer.
    ADD COLUMN due_at timestamptz;
ALTER TABLE payment
    ADD CONSTRAINT payment_state CHECK (
        state IN ('new', 'sent', 'waiting', 'approved', 'declined', 'to_collect', 'received')
    ),
    ADD CONSTRAINT payment_token CHECK (
        (token IS NULL) = (later IS NOT NULL OR state IN ('approved', 'declined'))
    ),
    ADD CONSTRAINT payment_later CHECK (
        CASE later
            WHEN 'on_delivery' THEN state IN ('to_collect', 'received')
            WHEN 'transfer' THEN state IN ('waiting', 'received', 'declined')
            ELSE state NOT IN ('to_collect', 'received')
        END
    ),
    ADD CONSTRAINT payment_due CHECK ((due_at IS NOT NULL) = (later IS NOT DISTINCT FROM 'transfer'));

-- For the list of staff.
CREATE INDEX payment_unpaid ON payment (id) WHERE later IS NOT NULL AND state IN ('to_collect', 'waiting');
