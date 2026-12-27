# Feature Specification: Cart totals

**Feature Branch**: `043-cart-totals`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: A3. **Needs**: A1 (cart), M1 (promotions, with the codes of M2), S1 (shipping rates), T1 (tax)

**Input**: User description: "Subtotal, discount, shipping and tax always add up."

## User Scenarios & Testing *(mandatory)*

A guest has a full cart, and wants to know what it costs with everything. For this, the shop must know where the goods go, how they are
sent, and which coupon codes the guest has. It remembers these choices.

### User Story 1 - What everything costs (Priority: P1)

A guest enters a country and a postcode, chooses a shipping method, and sees the whole sum.

**Why this priority**: nobody orders without knowing the price.

**Independent Test**: a cart with a discount, shipping and tax, compared with a calculation by hand, for prices with and without tax.

**Acceptance Scenarios**:

1. **Given** prices with tax and 10% off, **When** goods cost EUR 100.00 and shipping EUR 5.00, **Then** the guest pays EUR 95.00, and the answer says how much tax is inside.
2. **Given** prices without tax, **When** the same is asked, **Then** the tax comes on top.
3. **Given** any cart, **When** the sum is shown, **Then** goods, less the discount, plus shipping, plus the tax that is not inside, are exactly what the guest pays. The lines add up to it too.
4. **Given** a cart with only a gift card, **When** the guest has entered a country, **Then** no shipping method is needed.
5. **Given** a guest who comes back the next day, **When** the cart is read, **Then** the choices are still there, and the prices are those of now.

---

### User Story 2 - Coupon codes (Priority: P1)

A guest enters a code, and sees at once if it counts.

**Why this priority**: M2 has codes, but buyers cannot enter them yet.

**Independent Test**: codes that count, and codes that do not, for each reason.

**Acceptance Scenarios**:

1. **Given** the code EARLY for 10% off, **When** the guest enters "early", **Then** the discount is in the sum, and is shown with this code.
2. **Given** a code that nobody knows or that is used up, **When** it is entered, **Then** the answer says why it does not count, and the sum is the one without it.
3. **Given** a promotion that needs a code which the guest does not have, **When** the cart is read, **Then** nothing tells that this promotion exists.

---

### User Story 3 - What is missing (Priority: P2)

The client shows what the guest still has to do before an order is possible.

**Why this priority**: without it, a guest fails only at the end.

**Independent Test**: a cart for each thing that can be missing.

**Acceptance Scenarios**:

1. **Given** no address, **When** the cart is read, **Then** the answer says so. It has the sum of the goods, but not what the guest pays.
2. **Given** a chosen method that is not offered for a new address, **When** the cart is read, **Then** a method must be chosen again. No other one is taken silently.
3. **Given** a line that cannot be bought now, **When** the cart is read, **Then** it is marked. A line without a price is not in the sum.
4. **Given** a country without tax rates, **When** the cart is read, **Then** an order is not possible, and the guest is not told a sum without tax.

### Edge Cases

- An empty cart: nothing to pay, and an order is not possible.
- A discount of 100%: the goods cost nothing, and shipping may still cost something.
- A country has left the market since it was entered: an address is missing.
- No method fits the address: the answer says whether a postcode is missing or whether nothing is sent there.
- Two tabs change the address and the codes at the same moment: both count.
- A shipping company or a tax company does not answer: the client can try again, and the cart itself can still be read.
- The channel closes: nothing can be read, and the choices are there again when it opens.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody who has a cart MUST be able to set a country with a postcode, a shipping method, and up to 10 coupon codes for it. Nobody else MUST be able to read or change them.
- **FR-002**: The country MUST be one of the market. Each choice MUST be replaced as a whole, and setting one MUST NOT change the others. The guest MUST be able to have all of them forgotten.
- **FR-003**: Reading MUST give the goods, the discount, the shipping, the tax and what the guest pays, with the prices of now. They MUST add up exactly, for prices with and without tax.
- **FR-004**: Shipping and tax MUST be calculated from the values after discounts.
- **FR-005**: Each line MUST have its value, its discount and its tax, and these MUST add up to the sums, together with shipping.
- **FR-006**: The answer MUST have the shipping methods that fit, and the discounts with their names. It MUST say for each code whether it counts, or why not.
- **FR-007**: The answer MUST say what is missing for an order. As long as shipping or tax is not known, it MUST NOT say what the guest pays.
- **FR-008**: Reasons that are only for staff MUST NOT be in the answer: promotions that do not count, methods that do not fit, and missing weights.
- **FR-009**: Another module MUST get the same answer for the same guest. Each change MUST be in the change log, without the address and the codes.
- **FR-010**: Choices that nobody has changed for 90 days MUST go away by themselves.

### Key Entities

- **Choices**: a country, a postcode, a shipping method and codes. They belong to one buyer in one channel, as the cart does.
- **Totals**: what the cart costs now. They are never saved here.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random carts has a sum that does not add up, or that differs from a slow and simple calculation.
- **SC-002**: A cart with 100 lines, a discount, shipping and tax is calculated within 100 ms in 99 of 100 cases, in a shop with 100,000 variants.
- **SC-003**: No request of a guest shows or changes a choice of another one.

## Assumptions

- The whole address, with a name and a street, comes with the order (O1). Rates and tax need only the country and the postcode.
- Entering a code does not use it. That happens in the order, and then it can be used up.
- Someone can try to guess codes. A limit for how many requests one visitor can send comes with F20.
- Names of promotions and shipping methods are for buyers. They have one language for now.
- Whoever signs in keeps the choices with A2.
- Stock is not reserved.
