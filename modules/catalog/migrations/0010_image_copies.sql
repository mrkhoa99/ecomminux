-- Which copies were asked for, as a number that goes up when a later version makes other ones. 0 is none.
ALTER TABLE product_image ADD COLUMN copies_asked integer NOT NULL DEFAULT 0;
-- To find the products of a file.
CREATE INDEX product_image_file_id ON product_image (file_id);
