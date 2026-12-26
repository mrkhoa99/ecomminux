-- The IDs of files. No foreign key, because the files belong to the platform.
ALTER TABLE person ADD COLUMN photo bigint, ADD COLUMN contract bigint;
