CREATE TABLE attribute (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Never changes, because values are saved with it.
    code       text NOT NULL CONSTRAINT attribute_code UNIQUE,
    name       text NOT NULL,
    owner      text NOT NULL CHECK (owner IN ('product', 'variant')),
    kind       text NOT NULL
        CHECK (kind IN ('text', 'number', 'yes_no', 'date', 'choice', 'choices')),
    unit       text,
    max_length integer,
    min        numeric,
    max        numeric,
    decimals   integer,
    -- A list of a code and a name. It is here and not in its own table, so that an attribute is
    -- always read together with its choices.
    choices    jsonb NOT NULL,
    required   boolean NOT NULL,
    public     boolean NOT NULL,
    archived   boolean NOT NULL DEFAULT false,
    version    bigint NOT NULL DEFAULT 1
);

-- The values, by the code of their attribute. Those of archived attributes stay here.
ALTER TABLE product ADD COLUMN attributes jsonb NOT NULL DEFAULT '{}';
ALTER TABLE variant ADD COLUMN attributes jsonb NOT NULL DEFAULT '{}';
