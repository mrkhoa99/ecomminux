-- For the orders of some days, and their sums.
CREATE INDEX purchase_created ON purchase (created_at);
-- For staff who look for the orders of an email address.
CREATE INDEX purchase_email ON purchase (lower(email));
CREATE INDEX purchase_state_id ON purchase (state, id);
-- Old orders have no time zone. Only their channels are looked up.
CREATE INDEX purchase_no_zone ON purchase (channel_id) WHERE time_zone IS NULL;
