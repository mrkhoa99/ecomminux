# Feature Specification: Stock levels

**Feature Branch**: `037-stock-levels`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: I1. **Needs**: F4 (change log), C1 (products)

**Input**: User description: "Staff can count and correct stock at each location."

## User Scenarios & Testing *(mandatory)*

A **location** is a place with goods, such as a warehouse or a store. The **stock level** is how many pieces of a variant are there.

### User Story 1 - Count and correct (Priority: P1)

A staff member counts the shelves in Paris and enters the numbers. Later, two shirts are damaged, and a delivery of 50 arrives.

**Why this priority**: nothing can be sold safely without right numbers.

**Independent Test**: add locations, count, correct, and read the levels, also with many callers at once.

**Acceptance Scenarios**:

1. **Given** a location, **When** staff enter a count of 12 for a variant, **Then** its level there is 12. Other locations stay as they are.
2. **Given** a level of 12, **When** 2 are damaged and 50 are received, **Then** it is 60.
3. **Given** a level of 1, **When** staff take 2 away, **Then** this is refused. A level is never below zero.
4. **Given** two staff members who correct the same level at the same time, **When** both are saved, **Then** both count.
5. **Given** a level that changed after staff have read it, **When** they enter a count, **Then** it is refused, and they read again.
6. **Given** a variant that nobody has counted, **When** staff read its level, **Then** there is none. This is not the same as zero.

---

### User Story 2 - See why (Priority: P2)

The level is 3, but the shelf has 5. A staff member looks at what happened.

**Why this priority**: without the history, nobody can find a mistake.

**Independent Test**: change a level in every way, and compare the history with it.

**Acceptance Scenarios**:

1. **Given** some changes, **When** staff read the history of a variant, **Then** each has its time, location, reason and the level after it, the newest first.
2. **Given** any changes, **When** all of them are added up, **Then** the sum is the level.

---

### User Story 3 - Load a file (Priority: P2)

Another program knows the stock, and sends all numbers every night.

**Why this priority**: most merchants with several locations have such a program.

**Independent Test**: load a file, change some lines, and load it again.

**Acceptance Scenarios**:

1. **Given** a file with SKUs and the levels at some locations, **When** it is sent, **Then** each line is saved or has its mistakes, and the others go on.
2. **Given** the same file again, **When** it is sent, **Then** nothing changes, and the history has nothing new.

### Edge Cases

- A count that is the same as the level: nothing changes.
- The first count is zero: from now on the level is known.
- "Damaged" with a number above zero, or "received" with one below: refused, because it is a typing mistake.
- Several variants in one request, and one is wrong: nothing is saved.
- The same correction is sent twice because the answer was lost: it counts once (F5).
- The program or the database stops in the middle of a change: the level and its history are both saved or both not. The same request can be sent again, and counts once.
- A product is archived: its levels stay, because the goods are still there.
- Two callers count a variant for the first time at the same moment: the second one must read it again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add locations with a code and a name, and to change the name. The code MUST be unique and never change, because files use it.
- **FR-002**: Staff MUST be able to enter counts for 1 to 1,000 variants of a location at once. A count MUST be refused if the level has changed since it was read.
- **FR-003**: Staff MUST be able to correct 1 to 1,000 levels of a location at once, by a number of pieces and with a reason: received, returned, damaged, lost or other. Received and returned MUST add, damaged and lost MUST take away. A note is optional.
- **FR-004**: A level MUST be a whole number from 0 to 1,000,000,000. A request MUST be saved fully or not at all.
- **FR-005**: A level that nobody has entered MUST be different from zero, for staff and for other modules.
- **FR-006**: Staff MUST be able to read the levels of a product at all locations, and of all variants at a location.
- **FR-007**: Every change MUST have an entry in the history with the reason, the change and the level after it. Entries MUST never change. Their sum MUST be the level.
- **FR-008**: Staff MUST be able to load a file with levels by SKU and the code of the location. Locations that a line does not name MUST stay as they are.
- **FR-009**: Every change of a level or a location MUST be in the change log. Other modules MUST be able to read levels.
- **FR-010**: Reading, changing levels and managing locations MUST each have a permission.

### Key Entities

- **Location**: a place with goods.
- **Stock level**: how many pieces of a variant are at a location.
- **Stock change**: one entry of the history.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After random counts, corrections and files from 10 callers at the same time, every level is the sum of its history, none is below zero, and no accepted correction is lost.
- **SC-002**: A file with 100,000 variants at two locations is loaded within 5 minutes, and again without changes within 1 minute.
- **SC-003**: The levels of 100 variants at 10 locations are read within 10 ms in 99 of 100 cases, with 1,000,000 levels.

## Assumptions

- Pieces that are promised to buyers are I2. A level here is what is on the shelf.
- Which location serves which market comes with I2, because only a reservation needs it.
- Shoppers do not see levels yet. What they may see comes with the cart (A1).
- Moving goods from one location to another is two corrections. A transfer with goods on the way can come later.
- Locations are not deleted, and do not have an address yet. Shipping (S1) and pickup need one.
- Who made a change is in the audit record (F7).
