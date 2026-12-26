# Research: Image sizes

## 1. When are copies made?

**Decision**: once, in a job, after the image was saved.

- *At the first request of a size*: the first shopper waits, a stranger can ask for thousands of sizes, and each server needs the original.
- *While the photo is sent*: staff would wait, and photos that are never used would cost time too.
- *An outside image service*: good for large shops and still possible, but a small shop should not need it.

## 2. Who notices a new image?

**Decision**: a follower of `catalog.product` (F8). Its command finds the images of these products that have not been asked for, marks them and adds their jobs.

- One path for everything: `SetImages`, later loads (C13), and at the first start all images of the shop.
- When a later version makes other copies, it changes `RECIPE` and the name of the follower, and the build marks all images again.
- *Adding the job in `SetImages`*: about half a second faster, but the old images would need a second way.
- The last step of the job changes the product again, so the follower looks once more, and finds nothing to do.

**New before old**: jobs are taken in the order of their time, so 50,000 old images would hold up a new one for hours. The build therefore adds jobs of another kind, `catalog.make_old_copies`, with its own place on each worker.

## 3. Where are copies kept?

**Decision**: as rows of `kernel.file` with `copy_of`.

- The clean-up, `files check` and `files copy` of F17 work for them without a change.
- A copy is sent like every file. Until the last step of the job it is an unused file, so after a crash the clean-up removes it.
- The clean-up releases the copies when it takes their original.
- *A table of the catalog*: each module with images would write the same code.

A job is only given the storage through `Work::make_copies`. The kernel has the trait `MakeCopies`, and the crate `files` implements it. So a module needs no image library.

## 4. Which type?

**Decision**: WebP with quality 80, written with Google's `libwebp` through the crate `webp`.

- *JPEG*: larger, and not see-through.
- *AVIF*: smaller still, but takes many times longer.
- *WebP in Rust*: the crate `image` can only write it without loss, which makes photos several times larger.

The library is C code. It only gets pixels that we have made, and never a file from outside. Reading is done in Rust.

## 5. Looks

- **Direction**: the note of the camera is applied to JPEG and PNG, but not to WebP, as browsers do (F17).
- **Colours**: phones use Display P3. A copy without its colour profile would look pale, so the pixels are changed to sRGB. A profile that is damaged or not for RGB is ignored.
- **See-through**: hidden colours must not shine through at the edges, so they are weighted when the image gets smaller.
- **Hidden data**: only pixels are copied, so nothing else can get into a copy.

## 6. Limits

- The size is read first, and an image that would need more than 480 MB is not opened. How much a pixel needs was measured:

  | Image | Bytes for each pixel | Most megapixels |
  |---|---|---|
  | JPEG, as cameras and phones write it | 5 | 96 |
  | JPEG that appears step by step | 12 | 40 |
  | PNG with 8 bits, solid or see-through | 5 or 8 | 96 or 60 |
  | PNG with 16 bits, solid or see-through | 10 or 16 | 48 or 30 |
  | WebP, solid or see-through | 8 or 15 | 60 or 32 |
  | GIF | 13 | 36 |
- New images: 2 at the same time on each worker. Old ones: 1.
- WebP allows 16,383 pixels for each side. Copies that would be taller are left out.

## 7. Results

Measured on 2026-12-26 on a development computer.

| What | Goal | Result |
|---|---|---|
| Copies of a photo with 12 to 16 megapixels are ready, while 10,000 old ones wait (SC-002) | 5 seconds | 0.9 to 1.3 seconds |
| 24 pictures with 640 pixels in width (SC-001) | 2 MB | 0.45 MB, calculated from 8 real pictures. Their 24 originals have 70 MB |
| The same with a picture full of noise, the worst case | - | 3.6 MB instead of 105 MB |
| 160 edits of images, while 3 real workers are killed 24 times, 21 of them during a job (SC-003) | Nothing missing, nothing left | Every image has its copies, and nothing is left |
| A product with 100 images and 1,000 variants, with 2 million copies in the table (SC-004) | 100 ms | 10 to 14 ms |
| A page of a channel with main images (SC-004) | 200 ms | 4 ms |
| Memory for the largest image of each type that is opened (FR-008) | 512 MB | 300 to 500 MB |

- **Old images** take their time: one worker makes the copies of about 6,000 photos with 12 megapixels in an hour. A second worker doubles this. The shop works as before meanwhile.
- **Deliberate breaks**: 32 places were broken on purpose. 28 were noticed at first, and one more after a better test. The other three do no harm: two of them only repeat or reorder work, and one ignores a colour profile for print that the library refuses too.
