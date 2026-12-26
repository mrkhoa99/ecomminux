-- The product index: how products look to shoppers. Everything is twice, in the slots 0 and 1, so that
-- one can be read while the other one is filled. It can be built again from the catalog at any time.

-- One row for each channel and language.
CREATE TABLE product (
    slot       smallint NOT NULL,
    product_id bigint NOT NULL,
    channel_id bigint NOT NULL,
    -- Empty if the shop has no languages.
    language   text COLLATE "C" NOT NULL,
    name       text NOT NULL,
    -- The public ones that count here, by their code.
    attributes jsonb NOT NULL,
    PRIMARY KEY (slot, product_id, channel_id, language)
) PARTITION BY LIST (slot);
CREATE TABLE product_0 PARTITION OF product FOR VALUES IN (0);
CREATE TABLE product_1 PARTITION OF product FOR VALUES IN (1);

-- Those for sale. They are the same in all channels.
CREATE TABLE variant (
    slot       smallint NOT NULL,
    product_id bigint NOT NULL,
    id         bigint NOT NULL,
    sku        text NOT NULL,
    options    jsonb NOT NULL,
    attributes jsonb NOT NULL,
    PRIMARY KEY (slot, product_id, id)
) PARTITION BY LIST (slot);
CREATE TABLE variant_0 PARTITION OF variant FOR VALUES IN (0);
CREATE TABLE variant_1 PARTITION OF variant FOR VALUES IN (1);

-- The categories in which shoppers find a product, also those above.
CREATE TABLE product_category (
    slot        smallint NOT NULL,
    product_id  bigint NOT NULL,
    category_id bigint NOT NULL,
    -- The order that staff chose. Empty if the product is only in a category inside this one.
    place       bigint,
    PRIMARY KEY (slot, product_id, category_id)
) PARTITION BY LIST (slot);
CREATE TABLE product_category_0 PARTITION OF product_category FOR VALUES IN (0);
CREATE TABLE product_category_1 PARTITION OF product_category FOR VALUES IN (1);
CREATE INDEX product_category_category ON product_category (category_id, place);
