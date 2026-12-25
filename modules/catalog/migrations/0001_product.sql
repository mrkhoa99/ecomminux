CREATE TABLE product (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name        text NOT NULL,
    description text NOT NULL,
    state       text NOT NULL CHECK (state IN ('draft', 'active', 'archived')),
    version     bigint NOT NULL DEFAULT 1
);

CREATE INDEX product_state ON product (state, id);
-- For the normal list. Without it, a shop with many old products would read them all.
CREATE INDEX product_not_archived ON product (id) WHERE state <> 'archived';

-- The IDs of options, values and variants. They are taken before saving, so that a variant can name
-- a value that is new too.
CREATE SEQUENCE part_id;

CREATE TABLE product_option (
    id         bigint PRIMARY KEY,
    product_id bigint NOT NULL REFERENCES product,
    place      integer NOT NULL,
    name       text NOT NULL
);

CREATE INDEX product_option_product ON product_option (product_id);

CREATE TABLE option_value (
    id        bigint PRIMARY KEY,
    option_id bigint NOT NULL REFERENCES product_option,
    place     integer NOT NULL,
    value     text NOT NULL
);

CREATE INDEX option_value_option ON option_value (option_id);

-- The order of the variants is the order of their IDs.
CREATE TABLE variant (
    id         bigint PRIMARY KEY,
    product_id bigint NOT NULL REFERENCES product,
    sku        text NOT NULL,
    -- The SKU in lower case.
    sku_key    text COLLATE "C" NOT NULL,
    barcode    text,
    delivery   text NOT NULL,
    archived   boolean NOT NULL,
    -- One value for each option, sorted.
    value_ids  bigint[] NOT NULL,
    -- Checked at the end of a statement, so that two variants can swap.
    CONSTRAINT variant_sku UNIQUE (sku_key) DEFERRABLE INITIALLY IMMEDIATE,
    CONSTRAINT variant_values UNIQUE (product_id, value_ids) DEFERRABLE INITIALLY IMMEDIATE
);
