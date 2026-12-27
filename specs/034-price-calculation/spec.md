# Feature Specification: Price calculation

**Feature Branch**: `034-price-calculation`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: P3. **Needs**: P2 (price lists), F11 (hooks)

**Input**: User description: "The same input always gives the same price and the reasons."

## User Scenarios & Testing *(mandatory)*

The specs before this one know which price counts. This one calculates what a buyer pays for a **line**: a variant, and how many pieces of it. The answer has the price of one
piece, the total, and the **reasons**: each step that led to the price, with the price after it.

A shop can have rules of its own, such as "round all prices to 5 cents". A module can add such a rule, and then it counts everywhere.

### User Story 1 - The price with its reasons (Priority: P1)

A customer asks why 10 mugs cost EUR 80.00. A staff member sees: the base price is EUR 9.00, and the list "Wholesale" has EUR 8.00 from 10 pieces on.

**Why this priority**: the cart needs the total, and nobody trusts a price that cannot be explained.

**Independent Test**: set prices, ask for lines, and compare price, total and reasons with a calculation by hand.

**Acceptance Scenarios**:

1. **Given** a base price of EUR 9.00 and a list with EUR 8.00 from 10 pieces on, **When** staff ask for 10 pieces, **Then** the price is EUR 8.00, the total EUR 80.00, and the reasons are the base price with 9.00 and the list with 8.00.
2. **Given** a screw for EUR 0.0125, **When** staff ask for 3 and for 1,000 pieces, **Then** the totals are EUR 0.04 and EUR 12.50. Only the total is rounded.
3. **Given** a variant without a price, **When** staff ask, **Then** there is no price, no total and no reason. It is not free.
4. **Given** the same prices, **When** the same line is calculated again, **Then** everything in the answer is the same.

---

### User Story 2 - A rule of the shop (Priority: P1)

A developer adds a module that rounds prices in Switzerland to 5 cents. No other module is changed.

**Why this priority**: every larger shop has such a rule. If it only counted in the cart, the lists would show other prices.

**Independent Test**: add sample modules with rules whose order matters, and compare the prices for staff, in lists and for shoppers.

**Acceptance Scenarios**:

1. **Given** a module that rounds to 5 cents, **When** a price of 9.99 is calculated, **Then** it is 10.00, and the last reason names the rule.
2. **Given** two rules, **When** a price is calculated, **Then** they work in the order of the modules in the project, and each has its reason.
3. **Given** a rule that does not change a price, **When** it is calculated, **Then** the rule is not among the reasons.
4. **Given** a rule, **When** a shopper reads a list, sorts it or filters it by price, **Then** the prices are those with the rule.
5. **Given** a rule that gives a price below zero or in another currency, or that fails, **When** a price is calculated, **Then** there is no answer, and the log names the module.

---

### User Story 3 - The price on a product page (Priority: P2)

A shopper opens a mug on sale, and sees "EUR 7.00, before EUR 9.00". They enter 10 pieces, and see the new price and the total.

**Why this priority**: lists have the lowest price already. This adds the former price, each variant and the quantity.

**Independent Test**: ask as a visitor in an open and a closed channel, for variants that are for sale and others.

**Acceptance Scenarios**:

1. **Given** a sale, **When** a visitor asks for the prices of several variants in a channel, **Then** each has its price, its total and its former price, in the order of the question.
2. **Given** a variant that is archived, that this channel does not offer or that does not exist, **When** a visitor asks, **Then** the answer is the same as for one without a price.
3. **Given** a closed channel, **When** a visitor asks, **Then** it does not exist.
4. **Given** a price from a list, **When** a visitor asks, **Then** the answer says nothing about lists, reasons or later prices.

### Edge Cases

- A rule changes a sale price: the former price goes through the same rules. If it is not higher afterwards, there is none.
- A rule makes a price zero: this is allowed, and means free.
- A rule raises a price above the base price: allowed. A shop can have a surcharge.
- A module with a rule is added or removed: carts have the new prices at once, and lists after a rebuild of the index.
- The total does not fit into the largest amount: refused, with the name of the field.
- The time changes between two calculations: a list can begin in between. The moment is part of the input.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The platform MUST calculate the price of one piece and the total for a variant, a market, a quantity and a moment. Only the total is rounded, once, and a half goes up.
- **FR-002**: The answer MUST have the reasons in their order: the base price if there is one, the price list if its price counts, and each rule that changed the price. Each reason has the price after it, and the last one is the price of the answer.
- **FR-003**: The calculation MUST depend only on its input. It MUST NOT read a clock, chance or storage itself.
- **FR-004**: A module MUST be able to change the price of one piece at a named place, in the order of F11, and MUST name a reason.
- **FR-005**: The result of a rule MUST be a price that staff could enter too. Otherwise, or if the rule fails, the calculation MUST fail, and MUST NOT go on without the rule. A rule MUST NOT give a price to a variant without one.
- **FR-006**: The price of the same line MUST be the same for staff, shoppers, lists and other modules.
- **FR-007**: The former price MUST go through the same rules, and MUST be missing if it is not higher than the price.
- **FR-008**: A visitor MUST be able to ask for the prices, totals and former prices of 1 to 100 variants in an open channel, for a quantity.
- **FR-009**: A visitor MUST NOT learn the lists, the reasons or a later price, and MUST NOT see whether a variant without a price exists.

### Key Entities

- **Line**: a variant and a quantity, in a market.
- **Reason**: a step of the calculation, with the price after it.
- **Rule**: what a module does to each price.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random lines differs in price, total, reasons or former price from a slow and simple calculation, also with rules.
- **SC-002**: The prices of 100 variants are there within 20 ms in 99 of 100 cases, with 100,000 variants, 20 lists and 2 rules.
- **SC-003**: At 1,000 random moments, the price in the index is the same as that of the calculation, with 2 rules.

## Assumptions

- Discounts and coupons are promotions (M1), and tax is T1. They work with the total of this spec.
- Rules get the market, the currency, the variant and the quantity. Customer groups come with P5. More can be added when a rule needs it.
- Rules do not get the time. A price that changes with time is a price list, which the index knows in advance.
- Prices for shoppers are not kept in the response cache. The question takes few milliseconds, and the answer is always right.
- The list of quantities with their prices, such as "from 10 pieces on", comes when a storefront needs it. It can ask with a quantity.
