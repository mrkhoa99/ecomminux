# Feature Specification: Base prices

**Feature Branch**: `031-base-prices`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: P1. **Needs**: F2 (money), C4 (markets and channels)

**Input**: User description: "A variant has a price in each market."

## User Scenarios & Testing *(mandatory)*

The **base price** is what one unit of a variant costs in one market, before anything else counts, such as a group of customers, a quantity or
a discount. Each market has its own price in its own currency. The platform never converts one currency to another, because EUR 19.90
should not become JPY 3,187.

### User Story 1 - Set prices (Priority: P1)

A staff member opens a T-shirt, and enters EUR 19.90 for Europe and JPY 3,200 for Japan. The size XL costs a little more.

**Why this priority**: nothing can be sold without a price.

**Independent Test**: set, change and remove prices of variants in two markets, and read them.

**Acceptance Scenarios**:

1. **Given** a variant and two markets, **When** staff set a price in each, **Then** both are there, each in the currency of its market, and the prices of other variants stay.
2. **Given** the market Europe with the euro, **When** somebody sends a price in another currency, one below zero, or one for a variant that does not exist, **Then** nothing is saved, and the answer names every mistake.
3. **Given** two staff members who have read the same price, **When** both change it, **Then** the second one hears that it has changed, and the first change stays.
4. **Given** prices for many variants in one request, **When** one of them is wrong, **Then** none is saved.
5. **Given** a price, **When** it is removed, **Then** the variant has no price in this market. That is not the same as a price of zero, which means free.

---

### User Story 2 - Find missing prices (Priority: P2)

Before the market Japan opens, a staff member wants to know which variants still have no price there.

**Why this priority**: a variant without a price cannot be bought, and nobody finds it by hand among thousands.

**Independent Test**: price some of the variants of a shop, and compare the list with those that are left.

**Acceptance Scenarios**:

1. **Given** a market, **When** staff ask for the missing prices, **Then** they get every variant that could be sold there and has no price in this market.
2. **Given** a draft, an archived variant, or a product that the market does not offer, **When** staff ask, **Then** it is not in the list.

---

### User Story 3 - Load a file of prices (Priority: P1)

Most merchants keep their prices in another program. Every night it sends all of them, by SKU.

**Why this priority**: nobody types 20,000 prices, and prices change more often than products.

**Independent Test**: load a file, change some lines, and load it again.

**Acceptance Scenarios**:

1. **Given** a file with SKUs and their prices by market, **When** it is loaded, **Then** each variant has these prices, and the answer says what happened to each line.
2. **Given** a file that was loaded, **When** it is loaded again, **Then** nothing changes, and nothing is added to the change log.
3. **Given** a line with a mistake, such as an unknown SKU, **When** the file is loaded, **Then** nothing of this line is saved, the answer names all of its mistakes, and the other lines are loaded.
4. **Given** a price in a market that the file does not name, **When** it is loaded, **Then** this price stays.

### Edge Cases

- A unit price can be smaller than anyone can pay, such as USD 0.0125 for a screw. The total of the line is rounded, not the price.
- The market is closed, or the product is a draft: prices can be set, so that everything is ready on the first day.
- A variant is archived: its prices stay, and are there again if it comes back.
- Staff change a price while a file is loaded: the file wins for the prices that it contains, as for products.
- The same variant twice in one request: refused.
- A price that is already as asked: no new version, and nothing in the change log.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A variant MUST have at most one base price in each market. It MUST be exact, with up to 6 decimals.
- **FR-002**: A price MUST be in the currency of its market, and from zero to 1,000,000,000,000. Everything else MUST be refused.
- **FR-003**: Staff MUST be able to set and remove the prices of 1 to 1,000 variants of one market in one request, fully or not at all.
- **FR-004**: A change MUST be refused if the price has changed since the caller read it.
- **FR-005**: Staff MUST be able to read all base prices of a product.
- **FR-006**: Staff MUST be able to list the variants without a price in a market, among those that could be sold there.
- **FR-007**: A file MUST be able to set and remove prices by SKU and the code of the market. It MUST change only what it contains, be safe to load again, and refuse only the lines with mistakes.
- **FR-008**: Changing prices MUST need its own permission, so that a caller who may edit products cannot change what they cost, and the other way round. Seeing them MUST need a permission too.
- **FR-009**: Every changed price MUST be in the change log with its variant.
- **FR-010**: Other modules MUST be able to read the base prices of several variants in one market. A missing price MUST NOT look like zero.

### Key Entities

- **Base price**: a unit price of one variant in one market.
- **Version**: changes with each new price. A caller sends the one that it has read.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A file with prices for 100,000 variants is loaded in less than 5 minutes, and again without changes in less than 1 minute.
- **SC-002**: The first missing prices of a shop with 100,000 variants are there within 2 seconds, also if only the last one is missing.
- **SC-003**: The prices of 100 variants are read within 10 ms in 99 of 100 cases, in a shop with 100,000.
- **SC-004**: While 10 callers change the same prices, no accepted change is lost, and nobody waits for each other in a circle.

## Assumptions

- **Shoppers do not see base prices directly.** What a shopper pays also depends on price lists (P2). P3 calculates it, and P4 brings prices to the lists.
- Whether a price includes tax is a setting of the market. It comes with T1. Until then, a price is only a number that staff have agreed on.
- Former prices, such as "was EUR 25", come with P2. The law of the European Union asks for the lowest price of the last 30 days then.
- A price for a channel is not possible. Two channels with different prices are two markets, or get a price list in P2.
- A variant without a price cannot be bought. The cart (A1) must check that. This spec gives it the answer.
- An approval for large changes of prices comes with the rules for agents.
