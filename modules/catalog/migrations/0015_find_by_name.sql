-- For staff who look for a product by its name. `search` has the same rules for shoppers, but only for products that they can
-- see, and this module cannot use it.

-- Small letters without accents. The last ones have no accent in Unicode, but people type them so.
CREATE FUNCTION plain(text) RETURNS text LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
RETURN translate(replace(replace(replace(
    lower(regexp_replace(normalize($1, NFKD), '[\u0300-\u036f]', '', 'g') COLLATE pg_c_utf8),
    'ß', 'ss'), 'æ', 'ae'), 'œ', 'oe'), 'đøłıħŧð', 'dolihtd');

-- A word is cut, because an index cannot have very long ones. With its cost, or PostgreSQL reads all names and not the index.
CREATE FUNCTION words_of(text) RETURNS text[] LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE COST 1000
RETURN ARRAY(
    SELECT left(word, 100)
    FROM unnest(regexp_split_to_array(plain($1) COLLATE pg_c_utf8, '[^[:alnum:]]+'))
        WITH ORDINALITY AS w (word, place)
    WHERE word <> '' ORDER BY place);

-- Without a new column, so the table is not written again, and an older program can go on.
CREATE INDEX product_words ON product USING gin (array_to_tsvector(words_of(name)));
