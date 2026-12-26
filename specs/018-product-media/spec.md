# Feature Specification: Product media

**Feature Branch**: `018-product-media`

**Created**: 2026-12-26

**Status**: Approved

**Map code**: C6. **Needs**: C1 (products), F17 (file storage)

**Input**: User description: "Images can be added, ordered and linked to variants."

## User Scenarios & Testing *(mandatory)*

Nobody buys a T-shirt that they cannot see. Since F17, a module can accept files. This spec uses that for products: each
product gets a list of images, in an order that staff choose. The first one is the **main image**, which stands for the
product in lists.

A shopper who chooses "Red" wants to see the red shirt. So an image can be **linked to option values**, such as "Red".
It is then shown for every red variant, in all sizes, and also for a size that is added later. Without a link, an image
is shown for all variants, such as a photo of the washing label.

| Image | Linked to | Shown for |
|---|---|---|
| Washing label | - | All variants |
| Red shirt | Red | Red in S, M, L and all later sizes |
| Red and orange shirts together | Red, Orange | All red and all orange variants |
| Red shirt in S, worn | Red, S | Only the red shirt in S |

Several values of the same option mean "one of them". Values of different options mean "all of them". So one single
variant can have its own image too.

### User Story 1 - Give a product its images (Priority: P1)

A staff member sends four photos of a T-shirt, adds them to the product, and puts the best one first.

**Why this priority**: a product without an image can hardly be sold, and the other stories need images to work with.

**Independent Test**: send images, add them to a product, change their order, remove one, and read the product and the list after each step.

**Acceptance Scenarios**:

1. **Given** a product and four sent photos, **When** they are added in one request, **Then** the product shows all four in that order, each with its address, width and height, and the first is the main image.
2. **Given** these images, **When** the third is moved to the first place, **Then** it is the main image, and the others keep their order.
3. **Given** an image, **When** it is removed from the product, **Then** the product no longer shows it, and its file is removed later, as in F17.
4. **Given** a request with one photo that is already in the product and one file that is not an image, **When** it is saved, **Then** nothing is saved, and the answer names both problems.
5. **Given** two callers who have read the same images, **When** both save a change, **Then** the second is refused with the advice to read them again.

---

### User Story 2 - Show the right image for a variant (Priority: P1)

An agent links the photos of the red shirt to "Red", and those of the blue one to "Blue".

**Why this priority**: a shopper who chooses red and sees blue sends the shirt back, or does not buy it.

**Independent Test**: link images as in the table above, and read the images of each variant.

**Acceptance Scenarios**:

1. **Given** the images in the table above, **When** a caller reads the red variant in M, **Then** it gets the red shirt, then the red and orange shirts together, then the washing label, and not the one for "Red, S".
2. **Given** an image that is linked to "Red", **When** a red variant in XL is added to the product, **Then** it has this image without another request.
3. **Given** a variant without an image of its own, **When** a caller reads it, **Then** it has the images that are not linked.
4. **Given** an image that is linked to "Red", **When** staff try to remove the value "Red" from the product, **Then** this is refused, and the answer names the images. Renaming it to "Dark red" keeps the link.

---

### User Story 3 - Describe images in words (Priority: P2)

A staff member writes a short text for each image, such as "Red T-shirt from the front", also in French. Screen readers
read it to people who cannot see the image.

**Why this priority**: images work without it, but blind shoppers cannot use the shop, and in many countries shops must offer this.

**Independent Test**: write texts in two languages, read the product in three, and ask for the images without a text.

**Acceptance Scenarios**:

1. **Given** an image with a text in the main language and in French, **When** a product is read in French and in German, **Then** French readers get the French text, and German readers get the one in the main language.
2. **Given** an image without a text, **When** the product is read, **Then** the answer says that the text is missing, and does not invent one from the file name.
3. **Given** products with and without texts, **When** a caller asks which products have images without a text in a language, **Then** they get exactly those.

### Edge Cases

- A product has no images: it can still be active. Its main image is empty, and the client decides what to show.
- All images of a product are linked: the main image is still the first one of all.
- A variant matches no image, and every image is linked: it has no image of its own. The client can show the main image.
- An option is added to the product: links to the values of other options still work.
- An image is linked to a value of another product: this is refused.
- An image is turned on its side by the camera: the width and height are those that a shopper sees.
- A photo contains the place where it was taken: see the assumptions.
- A file starts like an image, but its size cannot be read: it is refused.
- A product is archived: its images can be read, but not changed, like the rest of the product. Its files are kept.
- A language is removed while images have texts in it: this is refused, as in C5 and C11.
- Two requests add images at the same moment and together pass the limit: the second is refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A product MUST be able to have up to 100 images, in an order that staff choose. The first is its main image. The same file MUST NOT be in a product twice.
- **FR-002**: Images MUST be JPEG, PNG, WebP, AVIF or GIF files of up to 20 MB, and are public. The platform MUST find out their width and height from the file, and refuse one where it cannot.
- **FR-003**: Callers MUST be able to add, order, link, describe and remove several images of a product in one request. All problems MUST be named together, and either everything is saved or nothing.
- **FR-004**: A change MUST be refused if the images were changed since the caller read them. An edit of the name or of a variant MUST NOT get in its way.
- **FR-005**: An image MUST be able to be linked to values of the options of its product. It is shown for a variant that has, for each option among these values, one of them. An image without a link is shown for all variants.
- **FR-006**: The images of a variant MUST be the linked ones that match, and then those without a link, each in the order of the product.
- **FR-007**: An option value MUST NOT be removed while an image is linked to it, whatever callers do at the same moment.
- **FR-008**: An image MUST be able to have a text of up to 500 characters in each language of the shop. A reader gets it in their language, and otherwise in the main one. Callers MUST be able to list the products with images that have no text in a language.
- **FR-009**: Reading a product MUST give its images and their links. Lists of products, also of a channel, MUST give the main image.
- **FR-010**: Changing images MUST need the permission to edit products, and reading them the one to read products. Each change MUST appear in the change log as a change of the product.

### Key Entities

- **Image**: a file in the list of a product, with its place, width, height, links and texts.
- **Main image**: the first image of a product.
- **Link**: connects an image to an option value of the same product.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A staff member who has sent 8 photos adds, orders, links and describes them with one request.
- **SC-002**: A shirt in 10 colours and 8 sizes needs one link for each photo, and not 8. A new size needs none.
- **SC-003**: While 10 callers add, move, link and remove images and edit option values of the same products, no accepted change is lost, no link points to a value that is gone, and every image that is shown can be read.
- **SC-004**: With 100,000 products and 500,000 images, a product with 100 images and 1,000 variants is read in less than 100 milliseconds, and a page of a channel with main images in less than 200 milliseconds.

## Assumptions

- **Smaller sizes are not included.** A shopper's phone should not load a photo of 10 MB for a small picture in a list. But making smaller images needs much computing time and its own rules, so it gets its own spec: C12 Image sizes, which this one adds to the map. Until then, staff send images that are ready for the web, or the operator uses an image service in front of the shop.
- **Photos are kept exactly as they were sent**, also with hidden data such as the place where they were taken. C12 can remove it from the smaller images. The guide tells staff about it.
- **Only images.** Videos and 3D models can be added later, when a shop needs them. The name "media" in the map leaves room for them.
- Images are the same in all markets and channels. Only their texts differ, and only by language.
- Images of categories, and small colour pictures for option values, are not included.
- An image belongs to one product. For another product, the file is sent again.
- Links use option values and not single variants, because staff think "the red one", and because later variants are then right from the start. A single variant is still possible, by linking one value of each option.
- Anybody who has the address of an image can see it, also for a draft. The address cannot be guessed (F17).
- Loading many images from a list of web addresses belongs to C7.
