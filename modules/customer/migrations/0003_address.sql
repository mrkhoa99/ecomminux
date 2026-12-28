-- Whoever changes the addresses of a customer holds the lock of the account.
CREATE TABLE address (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id bigint NOT NULL REFERENCES account ON DELETE CASCADE,
    version    bigint NOT NULL DEFAULT 1,
    -- The one that a storefront fills in.
    usual      boolean NOT NULL,
    name       text NOT NULL,
    company    text,
    street     text NOT NULL,
    city       text NOT NULL,
    region     text,
    postcode   text,
    -- Such as `FR`.
    country    text NOT NULL,
    phone      text
);
CREATE INDEX ON address (account_id, id);
CREATE UNIQUE INDEX address_usual ON address (account_id) WHERE usual;
