# Feature Specification: Load images

**Feature Branch**: `023-load-images`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: C14. **Needs**: C6 (product media), C7 (bulk changes), F8 (background worker)

**Input**: User description: "A file can bring images from web addresses."

## User Scenarios & Testing *(mandatory)*

A merchant with 20,000 products often has 60,000 photos. The other program knows where they are on the web. With this
spec, a line of a file (C7) can have these addresses, and the platform fetches the photos itself, in the background.

Fetching addresses that somebody else has written is dangerous: an address can lead to a machine inside the network of the
shop, such as one with passwords of the cloud. So this spec also says what the platform never fetches.

The users of this spec are developers of programs that send files, and operators.

### User Story 1 - Bring photos with a file (Priority: P1)

A line has two addresses. A minute after the load, the product has both photos in this order, with their texts.

**Why this priority**: products without photos do not sell, and nobody uploads 60,000 photos by hand.

**Independent Test**: load a file with addresses of a test server, and read the images of the products.

**Acceptance Scenarios**:

1. **Given** a line with three addresses, **When** the photos were fetched, **Then** the product has them in the order of the line, whichever arrived first.
2. **Given** a photo that is only for the colour red, **When** the line says so with the names of the option and the value, **Then** the photo is linked to it.
3. **Given** a worker that is killed at any moment, **When** another one goes on, **Then** every photo is there once.

---

### User Story 2 - Load the file again (Priority: P1)

The same file comes every night. One product has a new photo instead of the old one, and staff have added one by hand.

**Why this priority**: without it, each night adds all photos again, or removes the work of staff.

**Independent Test**: load a file, change it, change the images by hand, and load it again.

**Acceptance Scenarios**:

1. **Given** a file that was loaded, **When** it is loaded again, **Then** nothing is fetched and nothing changes.
2. **Given** a line where one address is another one now, **When** the new photo is there, **Then** the old one is gone. Until then, the old one is shown.
3. **Given** a photo that staff have added, **When** the file is loaded, **Then** it stays, at its place.
4. **Given** staff who have uploaded the same photo before, **When** the file brings it, **Then** the product has it once.

---

### User Story 3 - Fetch safely, and see what is missing (Priority: P1)

An address has a mistake, another server is slow, and somebody tries an address inside the network of the shop.

**Why this priority**: without the first part, a photo is missing and nobody knows. Without the second, the feature is a hole in the security of the shop.

**Independent Test**: load addresses that fail in every way, and read the list of missing images.

**Acceptance Scenarios**:

1. **Given** an address without a photo, **When** it was tried, **Then** the list of missing images has the key of the product, the address and the reason. The other photos are there.
2. **Given** a server that is down for an hour, **When** it is back, **Then** the photo arrives without a new load.
3. **Given** an address that leads to a machine inside the network, also through a name or a redirect, **When** it is loaded, **Then** nothing is sent to this machine.
4. **Given** an operator who has allowed one machine inside the network, **When** a line has its address, **Then** the photo is fetched from there.

### Edge Cases

- A photo at the same address changes: this is not noticed. A new photo needs a new address.
- Two lines have the same address: each product gets its own copy of the photo.
- Staff remove a photo of the file: the next load brings it back, as in C7. The file wins for what it contains.
- An option value of a photo is removed before the photo arrives: the photo is in the list of missing images.
- A product is archived before its photo arrives: the photo is not added.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A line MUST be able to have up to 100 images, each with an address, a text, its translations, and the option values that it is for. The load MUST NOT wait for them.
- **FR-002**: The images of a line MUST be in its order. Images that do not come from this source MUST stay, at their place.
- **FR-003**: Without `images`, nothing MUST change. With it, images that an earlier load of this source has brought and that are no longer in the list MUST be removed, but only when all images of the list are there.
- **FR-004**: An address that a product already has from this source MUST NOT be fetched again. An image with exactly the same bytes as another one of the product MUST NOT be added.
- **FR-005**: A failure that can pass MUST be tried again for about 1.5 hours. After that, and after other failures, the next load of the line MUST try once more, also if the line is the same.
- **FR-006**: Callers MUST be able to list the images of a source that are not there, with the product, its key, the address and the reason.
- **FR-007**: The platform MUST fetch only from public internet addresses. The address MUST be checked at the moment of the connection, and again for each redirect.
- **FR-008**: An operator MUST be able to allow named machines that are not public.
- **FR-009**: Each file MUST pass the same checks as an upload (C6): type, size and readable pixels. One attempt MUST end within 2 minutes.
- **FR-010**: Nothing secret of the shop MUST be sent to the other server.

### Key Entities

- **Loaded image**: an address that a source wants for a product, with the image that came from it, or the reason why there is none.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With one worker and a fast server, 1,000 photos are fetched within 5 minutes. Loading a file with 20,000 products and 40,000 addresses takes less than 5 minutes, and again without changes less than 30 seconds.
- **SC-002**: After 20 kills of workers at random moments, every photo is there exactly once.
- **SC-003**: Not one connection reaches a machine that is not public, for each kind of address that is not public, and each way to hide it.

## Assumptions

- **The same rule for lists as in C6:** `images` is the complete list of this source. For categories it is another rule (C13), because a photo that is replaced has a new address, and the old photo would stay for ever.
- Addresses with a user name and password are refused. They would be visible to all staff.
- Photos are fetched by at most 4 places on each worker, so that other servers are not flooded.
