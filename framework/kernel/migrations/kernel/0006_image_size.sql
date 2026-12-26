-- Only for images whose size could be read. As a person sees the image, so after the turn that a camera
-- has noted in it.
ALTER TABLE file
    ADD COLUMN width integer CHECK (width > 0),
    ADD COLUMN height integer CHECK (height > 0),
    ADD CHECK ((width IS NULL) = (height IS NULL));
