-- For showing the times, such as that of the order. Null for a payment from before this column, which shows UTC.
ALTER TABLE payment ADD COLUMN time_zone text;
