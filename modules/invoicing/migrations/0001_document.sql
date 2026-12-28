-- The company that sells in a market.
CREATE TABLE seller (
    -- Of the catalog.
    market_id      bigint PRIMARY KEY,
    version        bigint NOT NULL DEFAULT 1,
    details        jsonb NOT NULL,
    invoice_prefix text NOT NULL,
    credit_prefix  text NOT NULL
);

-- Whoever writes documents or sets a seller locks this whole table.
CREATE TABLE series (
    -- With a digit at the end, two series could have the same number.
    prefix     text PRIMARY KEY CHECK (prefix ~ '[^0-9]$'),
    -- Only this company may use the prefix.
    tax_number text NOT NULL,
    last       bigint NOT NULL DEFAULT 0 CHECK (last >= 0)
);

CREATE TABLE document (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind       text NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
    -- Together, they are the number for people.
    prefix     text NOT NULL REFERENCES series,
    place      bigint NOT NULL CHECK (place > 0),
    -- Of sales.
    order_id   bigint NOT NULL,
    invoice_id bigint REFERENCES document,
    -- Of payment. Null for an invoice, and for the rest of a cancelled order.
    refund_id  bigint UNIQUE,
    market_id  bigint NOT NULL,
    issued_at  timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Everything that it shows.
    content    jsonb NOT NULL,
    UNIQUE (prefix, place),
    CHECK ((kind = 'credit_note') = (invoice_id IS NOT NULL)),
    CHECK (kind = 'credit_note' OR refund_id IS NULL)
);

CREATE INDEX document_order ON document (order_id);
CREATE UNIQUE INDEX document_invoice ON document (order_id) WHERE kind = 'invoice';
CREATE UNIQUE INDEX document_rest ON document (order_id) WHERE kind = 'credit_note' AND refund_id IS NULL;

CREATE FUNCTION refuse_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'an invoice or a credit note never changes';
END
$$;

CREATE TRIGGER document_never_changes BEFORE UPDATE OR DELETE OR TRUNCATE ON document
    FOR EACH STATEMENT EXECUTE FUNCTION refuse_change();

-- Confirmed orders whose market has no seller.
CREATE TABLE waiting (
    order_id  bigint PRIMARY KEY,
    market_id bigint NOT NULL
);

CREATE INDEX waiting_market ON waiting (market_id, order_id);
