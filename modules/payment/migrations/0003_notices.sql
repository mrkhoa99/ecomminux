ALTER TABLE payment
    -- How many notices have come from the provider. The notices themselves can have personal data.
    ADD COLUMN notices bigint NOT NULL DEFAULT 0,
    -- Since when one of them waits for a question. Null if none does.
    ADD COLUMN noticed_at timestamptz;
