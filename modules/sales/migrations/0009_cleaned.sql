-- When staff removed the personal data from the order. Null: it is still there.
ALTER TABLE deleted_customer_order ADD COLUMN cleaned_at timestamptz;
CREATE INDEX deleted_customer_order_old ON deleted_customer_order (ordered_at) WHERE cleaned_at IS NULL;
