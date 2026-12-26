-- Version 2 of the index: words, an order by name, and filters. A program with version 1 can still write
-- rows, so every new column has a default.

-- Small letters without accents. The last ones have no accent in Unicode, but people type them so.
CREATE FUNCTION plain(text) RETURNS text LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
RETURN translate(replace(replace(replace(
    lower(regexp_replace(normalize($1, NFKD), '[\u0300-\u036f]', '', 'g') COLLATE pg_c_utf8),
    'ß', 'ss'), 'æ', 'ae'), 'œ', 'oe'), 'đøłıħŧð', 'dolihtd');

-- In their order. A word is cut, because an index cannot have very long ones.
CREATE FUNCTION words_of(text) RETURNS text[] LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
RETURN ARRAY(
    SELECT left(word, 100)
    FROM unnest(regexp_split_to_array(plain($1) COLLATE pg_c_utf8, '[^[:alnum:]]+'))
        WITH ORDINALITY AS w (word, place)
    WHERE word <> '' ORDER BY place);

ALTER TABLE product
    -- Of the name and the SKUs.
    ADD COLUMN words tsvector NOT NULL DEFAULT '',
    ADD COLUMN sort_name text COLLATE "C" NOT NULL DEFAULT '',
    -- Such as `material=leather`, see `filter.rs`.
    ADD COLUMN filters text[] COLLATE "C" NOT NULL DEFAULT '{}';
ALTER TABLE variant
    ADD COLUMN filters text[] COLLATE "C" NOT NULL DEFAULT '{}';

CREATE INDEX product_find ON product USING gin (words, filters);
CREATE INDEX product_name ON product (channel_id, language, sort_name, product_id);
CREATE INDEX variant_find ON variant USING gin (filters);
