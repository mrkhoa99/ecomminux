-- Until then, a pending order is not stuck. Null if it waits for a company, which answers soon.
ALTER TABLE purchase ADD COLUMN wait_until timestamptz;

-- Staff look for the orders of payments, also when they are confirmed already.
CREATE UNIQUE INDEX purchase_payment ON purchase (payment_id);
DROP INDEX purchase_pending;

-- For the lists of pending orders.
CREATE INDEX purchase_pending ON purchase (id) WHERE state = 'pending';
