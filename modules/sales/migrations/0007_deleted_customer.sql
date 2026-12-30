-- The orders of customers whose account was deleted. The orders keep the name, the address and the email address, and with this list
-- they can be found later. It has no personal data itself.
CREATE TABLE deleted_customer_order (
    purchase_id bigint PRIMARY KEY REFERENCES purchase,
    -- The number that the customer had. No other customer ever gets it.
    customer_id bigint NOT NULL,
    -- A copy, to find those that are old enough.
    ordered_at  timestamptz NOT NULL,
    deleted_at  timestamptz NOT NULL DEFAULT clock_timestamp()
);
-- For everything of one customer.
CREATE INDEX purchase_customer ON purchase (customer_id, id) WHERE customer_id IS NOT NULL;
