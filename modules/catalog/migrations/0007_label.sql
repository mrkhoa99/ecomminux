-- So that a version is never used twice, also after a translation was taken back.
CREATE SEQUENCE label_version;

-- No row is in the main language. Without a translation, a column is empty.
CREATE TABLE category_label (
    category_id bigint NOT NULL REFERENCES category ON DELETE CASCADE,
    language_id bigint NOT NULL REFERENCES language,
    name        text,
    description text,
    version     bigint NOT NULL DEFAULT nextval('label_version'),
    PRIMARY KEY (category_id, language_id)
);

CREATE TABLE attribute_label (
    attribute_id bigint NOT NULL REFERENCES attribute,
    language_id  bigint NOT NULL REFERENCES language,
    name         text,
    -- The translated names by the code of their choice.
    choices      jsonb NOT NULL DEFAULT '{}',
    version      bigint NOT NULL DEFAULT nextval('label_version'),
    PRIMARY KEY (attribute_id, language_id)
);

-- Names and values of options. All products share them.
CREATE TABLE word (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    language_id bigint NOT NULL REFERENCES language,
    option      text NOT NULL,
    -- Empty for the name of the option itself.
    value       text,
    -- What makes two words the same. Only PostgreSQL makes these, with a collation that does not depend on the database. Queries must
    -- use the same one for the words of products.
    option_key  text COLLATE "C" NOT NULL
        GENERATED ALWAYS AS (lower(option COLLATE pg_unicode_fast)) STORED,
    value_key   text COLLATE "C" NOT NULL
        GENERATED ALWAYS AS (coalesce(lower(value COLLATE pg_unicode_fast), '')) STORED,
    text        text NOT NULL,
    version     bigint NOT NULL DEFAULT nextval('label_version'),
    CONSTRAINT word_once UNIQUE (language_id, option_key, value_key)
);
