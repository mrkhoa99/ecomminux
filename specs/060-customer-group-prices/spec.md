# Feature Specification: Customer group prices

**Feature Branch**: `060-customer-group-prices`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: P5. **Needs**: P2 (price lists), U2 (customer groups)

**Input**: User description: "A customer group, such as wholesale, can have its own prices."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Set prices for a group (Priority: P1)

A shop sells a mug for EUR 9.00, and to other shops for EUR 7.00. Staff add a price list for the group Wholesale.

**Why this priority**: it is what the spec is for.

**Independent Test**: add a list for a group, and ask for the price with and without the group.

**Acceptance Scenarios**:

1. **Given** a list for Wholesale with EUR 7.00, **When** staff ask for the price, **Then** it is EUR 7.00 for Wholesale, and EUR 9.00 for guests and for other groups.
2. **Given** a sale for everybody with EUR 6.00, **When** staff ask for the price of Wholesale, **Then** it is EUR 6.00. The lowest price counts.
3. **Given** a list for a group, **When** it has a period or a price from 10 pieces on, **Then** both work as in every list.

---

### User Story 2 - The customer pays the price of the group (Priority: P1)

Anna has a small shop, and is in Wholesale. She signs in, and sees and pays EUR 7.00.

**Why this priority**: a price that only staff see is of no use.

**Independent Test**: sign in as a customer of the group, and look at the product, the cart and the total.

**Acceptance Scenarios**:

1. **Given** Anna is signed in, **When** she asks for prices, fills the cart and looks at the total, **Then** each has EUR 7.00.
2. **Given** a guest with the same cart, **When** they look, **Then** each has EUR 9.00, and nothing says that there is another price.
3. **Given** staff move Anna to another group, **When** she looks at the cart again, **Then** it has the prices of the new group.

### Edge Cases

- A variant has a price only for a group: others cannot buy it.
- A price of a group was low last week, and now there is a sale for everybody: the former price of a guest does not count what the guest could not pay.
- The group of a list is deleted: the list counts for nobody.
- A customer of General and a guest are not the same. A list for General is a price for everybody who signs in.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add a price list for one group. It never changes to another group. Without a group, a list is for everybody.
- **FR-002**: A list for a group MUST count only for customers who are in this group at that moment.
- **FR-003**: The lowest price that counts for the buyer MUST be the price, as before.
- **FR-004**: Prices for shoppers, the cart, discounts and totals MUST have the price for the group of whoever is signed in.
- **FR-005**: The former price MUST only count prices that this group could pay.
- **FR-006**: Staff MUST be able to ask for the price of a group, and MUST see the group of each list.
- **FR-007**: Nobody else MUST learn that a group has another price. Search, filters and sorting have the prices for everybody.
- **FR-008**: A rule for prices MUST get the group.

### Key Entities

- **Price list**: is for everybody, or for one group.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random prices and former prices differs from a simple calculation, with and without a group.
- **SC-002**: The prices of 100 variants are there within 20 ms in 99 of 100 cases, as in spec 034.

## Assumptions

- **Lists of products show the price for everybody**, because the index has one price for each market. A storefront asks for the prices of up to 100 variants when
  somebody is signed in. An index with prices for each group comes when a merchant needs to sort by them.
- A group price can only be lower than the price for everybody. A group that pays more is a rule at `pricing.unit_price`.
- The staff pages that try discounts, tax and shipping use the prices for everybody.
- Promotions for a group come later.
