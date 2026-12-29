-- For all countries that no other market has. Its own list is empty.
ALTER TABLE market ADD COLUMN rest boolean NOT NULL DEFAULT false;
CREATE UNIQUE INDEX market_rest ON market (rest) WHERE rest;

-- A new shop can sell without setting anything up. A shop that has a market stays as it is.
DO $$
BEGIN
    IF EXISTS (SELECT FROM market) THEN
        RETURN;
    END IF;
    INSERT INTO market (code, name, currency, countries, offers_all, open, rest)
    VALUES ('default', 'Default', 'USD', '{}', true, false, true);
    INSERT INTO channel (market_id, code, name, open)
    SELECT id, 'default', 'Default', false FROM market;
    IF NOT EXISTS (SELECT FROM language) THEN
        INSERT INTO language (code, name, main) VALUES ('en', 'English', true);
    END IF;
END $$;
