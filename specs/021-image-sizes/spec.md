# Feature Specification: Image sizes

**Feature Branch**: `021-image-sizes`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: C12. **Needs**: C6 (product media), F8 (background worker)

**Input**: User description: "A phone loads a small image, and not the photo as it was sent."

## User Scenarios & Testing *(mandatory)*

Staff send photos as they come from the camera, often with 5 MB or more. A page with 24 products would then load more than
100 MB on a phone. The photo can also say where it was taken.

With this spec, the platform makes smaller copies of each product image in the background. Clients choose the one that
fits the screen. The original stays as it is.

The users of this spec are shoppers, staff, and developers of clients.

### User Story 1 - Load a small image (Priority: P1)

A shopper opens a list of products on a phone. The page loads copies that are 320 or 640 pixels wide. On a large screen,
the product page loads a larger copy.

**Why this priority**: slow pages lose shoppers. This is the reason for the spec.

**Independent Test**: save photos of all types, wait for the copies, and compare their sizes and colours with the original.

**Acceptance Scenarios**:

1. **Given** a product with a new photo, **When** some seconds have passed, **Then** the product shows the addresses of smaller copies with their width and height.
2. **Given** a list of products, **When** a client reads it, **Then** each main image has its copies too.
3. **Given** a photo that a camera has noted as turned, or with the special colours of a phone, **When** a shopper sees a copy, **Then** it looks like the original.
4. **Given** a photo with the place where it was taken, **When** the copies are made, **Then** they do not have it.

---

### User Story 2 - Staff do not wait (Priority: P1)

A staff member saves 8 photos and gets the answer at once. The copies come a moment later, also if a server stops in between.

**Why this priority**: making copies takes much computing time. It must not slow down staff or shoppers.

**Independent Test**: save images while workers are stopped and started, and compare the products with their images.

**Acceptance Scenarios**:

1. **Given** a new photo, **When** the copies are not ready yet, **Then** the product shows the original with an empty list of copies.
2. **Given** a client that keeps its own copy of the products, **When** the copies are ready, **Then** the change log has a change of the product.
3. **Given** a photo from which no copies can be made, **When** a client reads the product, **Then** the original is shown as before.

---

### User Story 3 - Existing images get copies (Priority: P2)

A shop with 50,000 images installs this version. The copies of all images are made in the background, and nobody has to
send them again. New photos do not wait for the old ones.

**Why this priority**: a shop with old and new images would otherwise stay slow. It works without the shop doing anything.

**Independent Test**: start this version with the data of the version before.

**Acceptance Scenarios**:

1. **Given** images from an older version, **When** the new version starts, **Then** each of them gets its copies.
2. **Given** many old images that wait, **When** staff add a photo, **Then** its copies are ready as soon as in an empty shop.

### Edge Cases

- The photo is smaller than the smallest copy: it gets one copy with its own width. A copy is never larger than the original.
- A moving image: it gets no copies, because it would stand still.
- An AVIF image: it gets no copies in this spec, see the assumptions.
- A small file that claims to be huge: it is not opened, and gets no copies.
- A damaged photo: it gets no copies, and the log says so.
- An image is removed while its copies are being made: the copies are removed too.
- An image is removed: its copies are removed with it, after the same time.
- The same photo is in two products: both show its copies.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each JPEG, PNG and WebP image of a product, and each GIF that does not move, MUST get copies with 320, 640, 1280 and 1920 pixels in width, as far as they are smaller than the original. An original with up to 1920 pixels MUST also get a copy with its own width.
- **FR-002**: A copy MUST show the same as the original in a browser: the same direction, the same colours, and what can be seen through.
- **FR-003**: A copy MUST NOT have hidden data of the original, such as the place where it was taken.
- **FR-004**: Reading a product, and all lists with main images, MUST give the address, width and height of each copy, from small to large. The original MUST stay available without a change.
- **FR-005**: Making copies MUST NOT be part of the request that saves the images. Until they are ready, and where they cannot be made, the list MUST be empty.
- **FR-006**: Copies MUST appear all together. When they do, the change log MUST have a change of each product with this image. The version of the images MUST NOT change, so staff who edit them are not disturbed.
- **FR-007**: Images that a shop already has MUST get their copies without any action. New images MUST NOT wait for them.
- **FR-008**: One image MUST NOT take more than 512 MB of memory, whatever the file claims. An image that would need more gets no copies.
- **FR-009**: Copies MUST be kept, moved and checked like all files, and removed together with their original. After a crash at any moment, nothing MUST be left for ever.

### Key Entities

- **Original**: the file that staff have sent.
- **Copy**: a smaller file that the platform has made from an original.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Pictures of a list of 24 products, 640 pixels wide, have less than 2 MB together. The originals have 100 MB or more.
- **SC-002**: The copies of a photo with 12 megapixels are ready within 5 seconds after it was saved, also while 10,000 old images wait.
- **SC-003**: Images are added and removed while workers are killed at least 20 times. At the end, every image has all its copies, and no file is left without an owner after the clean-up.
- **SC-004**: A product with 100 images and 1,000 variants is still read in less than 100 milliseconds, and a page of a channel in less than 200 milliseconds, as in C6.

## Assumptions

- **All copies are WebP.** All current browsers show it, it is smaller than JPEG, and it can be see-through. The original stays for everything else, such as e-mails.
- **AVIF images get no copies.** They are already small for their width, and reading them needs a large library in another language. It can be added when a shop needs it.
- Copies keep the shape of the original. Cutting a part out of an image is not included.
- The widths are the same for all shops. They fit phones, tablets and large screens. When a later version changes them, all copies are made again.
- The operator does not need an image service in front of the shop, but can still use one.
- Copies need about a tenth to a half of the space of the originals.
- Only images of products. Other modules can use the same parts of the framework later.
- The hidden data stays in the original. Its address is known to anybody who can read the product, so the guide still tells staff about it.
