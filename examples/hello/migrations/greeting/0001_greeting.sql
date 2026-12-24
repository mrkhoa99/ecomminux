CREATE TABLE greeting (
    id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- An ID of the `people` module. There is no foreign key, because modules own their tables.
    person_id bigint NOT NULL,
    message   text NOT NULL
);
