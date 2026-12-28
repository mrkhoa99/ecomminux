# Feature Specification: Downloadable products

**Feature Branch**: `055-downloads`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: C8. **Needs**: C1 (products), F17 (file storage), O2 (finish an order)

**Input**: User description: "A buyer can download a file after payment, within its limits."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Download what was paid (Priority: P1)

A buyer has bought a book as a file. After the payment, they download it. Nobody else can.

**Why this priority**: it is the product.

**Independent Test**: orders in each state and with each way to pay, then the files as the buyer and as somebody else.

**Acceptance Scenarios**:

1. **Given** a confirmed and paid order, **When** the buyer starts a download, **Then** they get exactly the bytes that staff have sent.
2. **Given** an order that is not paid, is cancelled, or whose money has gone back completely, **When** the buyer starts a download, **Then** it is refused.
3. **Given** an order whose money is only held, **When** the buyer starts the first download, **Then** the money is taken first. Without it, there is no download.
4. **Given** the address of a file, **When** somebody else opens it, **Then** the answer is the same as for a file that does not exist.
5. **Given** a connection that breaks in the middle, **When** the buyer goes on within a day, **Then** it does not count again.

---

### User Story 2 - Sell files with limits (Priority: P1)

Staff add files to a variant, and say how often and for how many days a buyer can download them.

**Why this priority**: without files there is nothing to download, and without limits one buyer can share an order with everybody.

**Independent Test**: set files and limits, buy, and download until it is refused.

**Acceptance Scenarios**:

1. **Given** a limit of one download, **When** 20 requests start the same download at once, **Then** it counts once, and after a day the next one is refused.
2. **Given** a limit of 30 days, **When** they are over, **Then** no new download starts.
3. **Given** an old order, **When** staff change the limits, **Then** the order keeps those from the time when it was placed.
4. **Given** an old order, **When** staff replace a file with a corrected one, **Then** the buyer can download the new one.

---

### User Story 3 - Help a buyer (Priority: P2)

A buyer has lost a computer, and the limit is reached. Staff let the limits of the order begin again.

**Why this priority**: it happens in every shop, but the first two stories work without it.

**Independent Test**: reach the limits, renew them, and download again.

**Acceptance Scenarios**:

1. **Given** an order whose limits are reached, **When** staff renew it, **Then** the buyer has all downloads and days again, from now.
2. **Given** a question about an order, **When** staff look at it, **Then** they see which file was downloaded when.

### Edge Cases

- Three pieces of the same variant: three times as many downloads.
- An order from before the variant had files: the buyer gets them, with the first limits.
- An open download at the moment when the days are over: it can still be finished within its day. When the order is cancelled, it ends at once.
- A product that is no longer sold: its buyers can still download.
- One order with a shirt and a file: both work. The first of them that leaves takes the held money.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff with a permission of their own MUST be able to give a variant that is downloaded up to 100 files of any type, change them, and set two optional limits: downloads of each file for each piece, and days.
- **FR-002**: A buyer MUST be able to download the files of an own order only after it is confirmed and the shop has its money. Money that is only held MUST be taken before.
- **FR-003**: No download may start for an order that is cancelled or completely refunded.
- **FR-004**: A file MUST be readable only by a buyer who has started its download, and by staff who may change it. Each other answer MUST look like a file that does not exist.
- **FR-005**: A download MUST count once when it starts, and it MUST be possible to continue it for 24 hours without counting again.
- **FR-006**: No download may start above the limits, also with many requests at once.
- **FR-007**: An order MUST keep the limits from the time when it was placed, and MUST get the files that the variant has now.
- **FR-008**: Buyers MUST see the files of their own orders, with what is left of the limits.
- **FR-009**: Staff MUST be able to let the limits of an order begin again, and to see its downloads.
- **FR-010**: Each change of files, each counted download and each renewal MUST be in the change log.

### Key Entities

- **Files of a variant**: an ordered list, with its limits.
- **Download**: a file that a buyer has started to read, for one order. It counts once and is open for a day.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 2,400 random actions by six people at once on 100 orders, no buyer has more downloads than allowed, and nothing was downloaded without money or after the order was cancelled.
- **SC-002**: Of 20 requests that start the same download at once, exactly one counts.
- **SC-003**: Starting a download takes less than 50 ms in 99 of 100 cases, without the provider, in a shop with a million old downloads.

## Assumptions

- A started download can be read as often as the buyer likes for 24 hours. The shop cannot know whether a browser has saved the whole file.
- The days count from the confirmation of the order.
- Nothing stops buyers from passing on a file that they have. Licence keys, watermarks and streaming are not included.
- If the buyer never downloads and nothing is shipped, held money is not taken by itself. Staff take it, or the shop uses a method that takes it at once.
- Emails with links come later. The page of the order has the files.
- The largest file is 1 GB, as for all files.
