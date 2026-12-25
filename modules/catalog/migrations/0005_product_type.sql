CREATE TABLE product_type (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text NOT NULL,
    -- Codes of attributes. They never change and are never deleted.
    attributes text[] NOT NULL,
    -- A list of names with their values, for new products.
    options    jsonb NOT NULL,
    delivery   text NOT NULL,
    archived   boolean NOT NULL DEFAULT false,
    version    bigint NOT NULL DEFAULT 1
);

ALTER TABLE product ADD COLUMN type_id bigint REFERENCES product_type;
CREATE INDEX product_of_type ON product (type_id, id) WHERE type_id IS NOT NULL;
