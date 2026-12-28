-- The facts of the total, to calculate it again. Nothing changes a row.
CREATE TABLE calculation (
    purchase_id bigint PRIMARY KEY REFERENCES purchase,
    record      jsonb NOT NULL
);
