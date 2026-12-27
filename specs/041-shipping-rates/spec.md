# Feature Specification: Shipping rates

**Feature Branch**: `041-shipping-rates`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: S1. **Needs**: F2 (money), C4 (markets), F12 (replaceable services)

**Input**: User description: "A cart and address give the available methods and prices."

## User Scenarios & Testing *(mandatory)*

A **shipping method** is a way to send an order, such as "Standard" or "Express". Which ones a buyer can choose, and what they cost, depends
on the address and on what is sent.

The checkout does not exist yet (A3). Until then, staff can try a list of variants with an address. The checkout will use the same
calculation.

### User Story 1 - Offer shipping methods (Priority: P1)

A staff member adds "Standard" for France and Belgium: EUR 4.90 up to 1 kg, EUR 7.90 up to 10 kg, and free from EUR 50.00 on.

**Why this priority**: without it, nobody can order anything that is sent.

**Independent Test**: add methods, and try variants with different addresses, weights and prices.

**Acceptance Scenarios**:

1. **Given** this method, **When** goods of 1,000 g go to France, **Then** it costs EUR 4.90. With 1,001 g it costs EUR 7.90, and with 10,001 g it is not offered.
2. **Given** a method that is free from EUR 50.00 on, **When** the goods cost EUR 49.99, 50.00 and 60.00, **Then** it is not free, free, and free.
3. **Given** a method for France only, **When** the address is in Belgium, **Then** it is not offered, and staff see the reason.
4. **Given** several methods that fit, **When** somebody asks, **Then** the cheapest comes first.
5. **Given** a method that is not active, **When** somebody asks, **Then** it is not there.

---

### User Story 2 - Places with other prices (Priority: P2)

A parcel to Corsica costs more than one to Paris, but both are in France. Postcodes in Corsica begin with 20.

**Why this priority**: many countries have islands, and one price for all of them costs the shop money. Countries are enough to begin with.

**Independent Test**: one method except for some postcodes, and one only for them.

**Acceptance Scenarios**:

1. **Given** "Standard" except for postcodes with 20, and "Islands" only for them, **When** the postcode is 75001 or 20000, **Then** exactly the right one is offered.
2. **Given** such a method, **When** the address has no postcode, **Then** it is not offered, and the reason says that the postcode is missing.
3. **Given** the postcode "sw1a 1aa" and a rule for "SW1A", **When** somebody asks, **Then** it fits. Spaces, hyphens and small letters do not matter.

---

### User Story 3 - Ask a shipping company (Priority: P1)

A developer writes a module that asks a shipping company for its prices, and replaces the whole calculation.

**Why this priority**: large shops do it, and the checkout must not need a change for it later.

**Independent Test**: a sample module that replaces the calculation, with good and wrong answers.

**Acceptance Scenarios**:

1. **Given** a module that replaces the calculation, **When** somebody asks, **Then** its methods are the answer.
2. **Given** an answer with a price below zero, in another currency, or with the same method twice, **When** somebody asks, **Then** the request fails, and no buyer sees it.
3. **Given** a company that does not answer, **When** somebody asks, **Then** the request ends after 5 seconds, and says that the caller can try again.

### Edge Cases

- A variant has no weight: methods whose price depends on the weight are not offered, and staff see the reason. It never counts as zero.
- Nothing in the list is sent, such as only gift cards: no method is needed, and the answer says so.
- Some things are sent and others not: only what is sent counts, also for "free from".
- The address is in a country that the market does not sell to: refused.
- A country leaves the market: methods can keep it, but nobody can order there.
- Two staff members change the same method: the second one must read it again.
- A variant does not exist: refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add a shipping method to a market, and to change everything of it except the market and its code. Only an active one MUST be offered.
- **FR-002**: A method MUST have 1 to 50 prices, each up to a weight. The last one MAY be for any weight. The first one that fits counts, and above the last one the method MUST NOT be offered.
- **FR-003**: Staff MUST be able to set from which value of the shipped goods on a method is free.
- **FR-004**: Staff MUST be able to limit a method to countries of the market, and to postcodes by how they begin, or to all except some.
- **FR-005**: Staff MUST be able to set the weight of a variant in grams. A missing weight MUST NOT count as zero.
- **FR-006**: The answer for goods and an address MUST have the methods that fit with their prices, the cheapest first, and for each other active one why it is not offered. If nothing is shipped, it MUST say so.
- **FR-007**: Staff MUST be able to try this. Other modules MUST be able to use it with their own values for the lines.
- **FR-008**: Another module MUST be able to replace the calculation. Each answer MUST be checked, and MUST NOT take longer than 5 seconds.
- **FR-009**: Reading and changing MUST have their own permissions. Every change MUST be in the change log.

### Key Entities

- **Shipping method**: a code, a name, a market, places, prices by weight, and from which value on it is free.
- **Weight**: how heavy a variant is, with its packaging.
- **Rate**: a method that a buyer can choose, with its price.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random requests differs from a slow and simple calculation.
- **SC-002**: With 100 lines and 100 methods, the answer takes less than 50 ms in 99 of 100 cases.
- **SC-003**: While 10 callers change the same method, no accepted change is lost.

## Assumptions

- Prices are for the whole order, also if it leaves in several parcels.
- The size of a parcel does not count. A module that replaces the calculation can add it.
- The name of a method is in one language. Translations come when the checkout needs them.
- The value of the goods is what the caller gives. The checkout will give it after discounts. When staff try it, it is the price of now.
- Tax on shipping is T1, and free shipping by promotion or coupon is a later spec.
- Methods are not deleted, because orders will name them. Staff can make them inactive.
- Pickup in a store and dates of delivery are not part of this.
