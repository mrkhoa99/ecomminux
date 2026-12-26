-- A smaller copy that the platform has made from an image. Its only use is the original.
ALTER TABLE file ADD COLUMN copy_of bigint REFERENCES file ON DELETE SET NULL;
CREATE INDEX file_copy_of ON file (copy_of) WHERE copy_of IS NOT NULL;
