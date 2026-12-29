-- For tests that set up their own markets, and count from the ID 1. Without effect in a shop that has changed.
DO $$
BEGIN
    IF (SELECT array_agg(code) FROM catalog.market) = ARRAY['default'] THEN
        TRUNCATE catalog.market, catalog.channel, catalog.language RESTART IDENTITY CASCADE;
    END IF;
END $$;
