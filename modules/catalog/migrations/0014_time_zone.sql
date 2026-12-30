-- For showing times, such as `Europe/Paris`. All times are saved without one, as moments.
ALTER TABLE market ADD COLUMN time_zone text NOT NULL DEFAULT 'UTC';
-- Null: that of the market.
ALTER TABLE channel ADD COLUMN time_zone text;
