-- The database works them out from the owner, also for old orders, so they always fit it.
ALTER TABLE purchase
    -- 1 for a guest, 0 for a customer. It stays if the account is deleted.
    ADD COLUMN guest smallint NOT NULL
        GENERATED ALWAYS AS (CASE WHEN owner LIKE 'customer %' THEN 0 ELSE 1 END) STORED,
    -- Of the module `customer`. Null for a guest.
    ADD COLUMN customer_id bigint
        GENERATED ALWAYS AS (substring(owner FROM '^customer ([0-9]+)$')::bigint) STORED,
    ADD CONSTRAINT purchase_guest CHECK ((guest = 1) = (customer_id IS NULL));
-- For the list of only one kind.
CREATE INDEX purchase_guest_id ON purchase (guest, id);
