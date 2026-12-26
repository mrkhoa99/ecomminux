-- Images that another program wants for a product. A job fetches each one from its address.
CREATE TABLE loaded_image (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    product_id bigint NOT NULL REFERENCES product,
    source     text COLLATE "C" NOT NULL,
    address    text COLLATE "C" NOT NULL CHECK (octet_length(address) <= 2000),
    -- In the list of the last load. Empty if the address is no longer in it.
    place      integer CHECK (place >= 0),
    -- The text, the translations and the option values of the last load.
    wanted     jsonb NOT NULL,
    -- Empty until the image is there, and again after staff have removed it.
    image_id   bigint REFERENCES product_image ON DELETE SET NULL,
    -- When a job was added. Empty when it has ended.
    asked_at   timestamptz,
    -- Why the last job has failed.
    code       text,
    message    text,
    CHECK (num_nonnulls(image_id, asked_at, code) <= 1),
    CONSTRAINT loaded_image_address UNIQUE (product_id, source, address)
);
CREATE INDEX loaded_image_image ON loaded_image (image_id);
CREATE INDEX loaded_image_missing ON loaded_image (source, id)
    WHERE image_id IS NULL AND place IS NOT NULL;
