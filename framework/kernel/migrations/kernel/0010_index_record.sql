-- Records that a change concerns, and that are not written into their index yet. They are here only if
-- there are many, so that new changes do not wait for all of them.
CREATE TABLE index_record (
    -- Such as `search.products`.
    name      text NOT NULL,
    record_id bigint NOT NULL,
    PRIMARY KEY (name, record_id)
);
