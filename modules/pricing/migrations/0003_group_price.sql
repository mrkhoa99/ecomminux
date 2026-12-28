-- Of the module `customer`. Null for everybody. It never changes.
ALTER TABLE price_list ADD COLUMN group_id bigint;
-- Who could pay it. Null for everybody.
ALTER TABLE past_price ADD COLUMN group_id bigint;
