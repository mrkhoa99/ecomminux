-- For staff. `group` alone is a word of SQL.
CREATE TABLE customer_group (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version bigint NOT NULL DEFAULT 1,
    -- Never changes, such as `wholesale`.
    code    text NOT NULL CONSTRAINT customer_group_code UNIQUE,
    name    text NOT NULL
);

-- The first row has the ID 1. New customers are in it, and nobody can delete it.
INSERT INTO customer_group (code, name) VALUES ('general', 'General');
-- A start for a new shop. Staff can rename and delete them.
INSERT INTO customer_group (code, name) VALUES
    ('wholesale', 'Wholesale'), ('retailer', 'Retailer'), ('vip', 'VIP');

-- Also puts everybody who has an account already in the first group.
ALTER TABLE account ADD COLUMN group_id bigint NOT NULL DEFAULT 1 REFERENCES customer_group;
CREATE INDEX ON account (group_id, id);
