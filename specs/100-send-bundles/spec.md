# Feature Specification: Send a bundle

**Feature Branch**: `100-send-bundles`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: O9. **Needs**: O8, O6 (fulfil an order)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec adds "ship together" and "ship separately", in the module `fulfilment`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A bundle that is sent together (Priority: P1)

The set is packed in one box.

**Independent Test**: try to send one part alone.

**Acceptance Scenarios**:

1. **Given** a set that is sent together, **When** staff send it, **Then** the parcel has the set, and the pieces of all its parts leave the shelf.
2. **Given** the same set, **When** staff want to send only a mug, **Then** it is refused, and the answer says that the set is sent together.

### User Story 2 - A bundle that is sent in parts (Priority: P1)

The camera is here today, and the bag comes tomorrow.

**Independent Test**: send the parts in two parcels.

**Acceptance Scenarios**:

1. **Given** a set that is sent in parts, **When** staff send the camera, **Then** the order shows that the bag of this set is still open.
2. **Given** the last part, **When** staff send it, **Then** the set is completely sent.

### Edge Cases

- **Parts are at different locations**: a bundle that is sent together can only leave from a location with all its reserved parts. Staff see this before.
- **Virtual parts**: are never in a parcel, and do not keep a bundle open.
- **A parcel comes back**: each variant goes back on the shelf, as in O6.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to send whole pieces of a bundle that is sent together, and never single parts of it.
- **FR-002**: Staff MUST be able to send the parts of another bundle in any number of parcels, like other lines.
- **FR-003**: A parcel MUST keep for each piece to which line and which part of the order it belongs.
- **FR-004**: The same variant in several lines of an order MUST be counted for each line. No piece may leave twice.
- **FR-005**: What is still open MUST be shown for each line and each part.
- **FR-006**: A parcel, the level and the reservation MUST be saved together or not at all.
- **FR-007**: Buyers MUST see bundles in their parcels with the names from the order.
- **FR-008**: Staff MUST be able to see before sending which bundles cannot leave together, and from which location each part comes.

### Key Entities

- **Parcel**: now knows the line and the part of each piece.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 500 random orders with bundles that are sent and returned by several people at once, every piece is on the shelf, reserved or in a parcel, exactly once.
- **SC-002**: Of 20 people who send the same bundle at once, exactly one succeeds.

## Assumptions

- In Magento, a shipment of single parts must name the bundle too. Here, the parcel finds the bundle from the part.
- Reserving at one location stays the first choice of I2. If a bundle that is sent together is split between locations, staff move the goods first. A better distribution comes when a shop needs it.
