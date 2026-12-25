CREATE TABLE category (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Empty at the top of the tree. Loops are refused by the code, see `category::store::lock`.
    parent_id   bigint REFERENCES category,
    -- The order among those with the same parent. There is free space between two places.
    place       bigint NOT NULL,
    name        text NOT NULL,
    description text NOT NULL,
    visible     boolean NOT NULL,
    version     bigint NOT NULL DEFAULT 1
);

CREATE INDEX category_parent ON category (parent_id);

CREATE TABLE category_product (
    category_id bigint NOT NULL REFERENCES category ON DELETE CASCADE,
    product_id  bigint NOT NULL REFERENCES product,
    place       bigint NOT NULL,
    PRIMARY KEY (category_id, product_id),
    -- Checked at the end of a statement, so that many products can change places.
    CONSTRAINT category_product_place UNIQUE (category_id, place) DEFERRABLE INITIALLY IMMEDIATE
);

CREATE INDEX category_product_product ON category_product (product_id);
