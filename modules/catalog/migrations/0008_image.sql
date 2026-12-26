-- Goes up with each change of the images, so that nobody undoes the work of others. Separate from
-- `version`, because a new photo must not get in the way of somebody who edits the name.
ALTER TABLE product ADD COLUMN images_version bigint NOT NULL DEFAULT 1;

CREATE TABLE product_image (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    product_id bigint NOT NULL REFERENCES product,
    -- 0 is the main image.
    place      integer NOT NULL CHECK (place >= 0),
    -- In `kernel.file`. The kernel knows that the file is used.
    file_id    bigint NOT NULL,
    -- For people who cannot see the image, in the main language.
    text       text CHECK (text <> ''),
    CONSTRAINT product_image_file UNIQUE (product_id, file_id),
    -- Checked at the end of a statement, so that images can swap.
    CONSTRAINT product_image_place UNIQUE (product_id, place) DEFERRABLE INITIALLY IMMEDIATE
);
CREATE INDEX product_image_without_text ON product_image (product_id) WHERE text IS NULL;

-- An image is shown for the variants that have, for each option among its values, one of them. Without
-- any row, it is shown for all.
CREATE TABLE image_link (
    image_id bigint NOT NULL REFERENCES product_image ON DELETE CASCADE,
    -- A value with an image cannot be deleted.
    value_id bigint NOT NULL REFERENCES option_value,
    PRIMARY KEY (image_id, value_id)
);
CREATE INDEX image_link_value ON image_link (value_id);

-- The texts in the other languages.
CREATE TABLE image_text (
    image_id    bigint NOT NULL REFERENCES product_image ON DELETE CASCADE,
    language_id bigint NOT NULL REFERENCES language,
    text        text NOT NULL CHECK (text <> ''),
    PRIMARY KEY (image_id, language_id)
);
CREATE INDEX image_text_language ON image_text (language_id);
