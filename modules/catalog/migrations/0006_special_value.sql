CREATE TABLE language (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Such as `fr` or `pt-BR`. It never changes.
    code    text NOT NULL CONSTRAINT language_code UNIQUE,
    name    text NOT NULL,
    -- The language of the values in `product`.
    main    boolean NOT NULL,
    version bigint NOT NULL DEFAULT 1
);

CREATE UNIQUE INDEX language_main ON language (main) WHERE main;

-- One counter for all rows, so that a row that is deleted and made again never has an old version.
CREATE SEQUENCE special_version;

-- What is different for a product in one place and language. A row without values is deleted.
CREATE TABLE special_value (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    product_id  bigint NOT NULL REFERENCES product,
    -- Without both, the values count everywhere.
    market_id   bigint REFERENCES market,
    channel_id  bigint REFERENCES channel,
    -- Empty for the main language, also if the shop has no languages.
    language_id bigint REFERENCES language,
    name        text,
    description text,
    -- By the code of their attribute, as in `product`. Those of archived attributes stay here.
    attributes  jsonb NOT NULL DEFAULT '{}',
    version     bigint NOT NULL DEFAULT nextval('special_version'),
    CHECK (market_id IS NULL OR channel_id IS NULL),
    -- Otherwise, it would be the normal value.
    CHECK (num_nonnulls(market_id, channel_id, language_id) > 0),
    CONSTRAINT special_value_place
        UNIQUE NULLS NOT DISTINCT (product_id, market_id, channel_id, language_id)
);
