-- The names of products in other programs. A load finds a product by it.
CREATE TABLE product_key (
    source     text COLLATE "C" NOT NULL CHECK (source ~ '^[a-z0-9_-]{1,40}$'),
    key        text COLLATE "C" NOT NULL CHECK (char_length(key) BETWEEN 1 AND 200),
    product_id bigint NOT NULL REFERENCES product,
    -- SHA-256 of the last loaded line, and the version of the product after it. If both are still the
    -- same, there is nothing to load.
    line       bytea NOT NULL CHECK (length(line) = 32),
    version    bigint NOT NULL,
    PRIMARY KEY (source, key),
    CONSTRAINT product_key_product UNIQUE (product_id, source)
);
