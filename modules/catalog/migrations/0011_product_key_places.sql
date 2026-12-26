-- A fingerprint of the categories, settings of markets and special values of the product after the last
-- load of a line that has some. They can change without a new version of the product.
ALTER TABLE product_key ADD COLUMN places text;
