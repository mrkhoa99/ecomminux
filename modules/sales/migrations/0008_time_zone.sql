-- That of the channel when the order was placed, so its dates stay the same if the channel gets another one. Null for an order from
-- before this column, because nobody knows it.
ALTER TABLE purchase ADD COLUMN time_zone text;
