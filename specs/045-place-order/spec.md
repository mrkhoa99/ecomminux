# Feature Specification: Place an order

**Feature Branch**: `045-place-order`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O1. **Needs**: A3 (cart totals), I2 (stock reservation), Y1 (payment providers)

**Input**: User description: "Stock and a pending order are saved together."

## User Scenarios & Testing *(mandatory)*

A guest has a cart, an address, a shipping method and a payment token. With one request, all of this becomes an order. The order is pending
until the payment has a result, which is O2.

### User Story 1 - Order a cart (Priority: P1)

A guest orders. The shop holds the goods, uses the coupon codes and starts the payment, all together or not at all.

**Why this priority**: it is what the spec is for.

**Independent Test**: an order, and orders that fail at each step.

**Acceptance Scenarios**:

1. **Given** a complete cart, **When** the guest orders, **Then** there is a pending order, its goods are reserved, its codes are used, its payment has started, and the cart is empty.
2. **Given** goods that are gone meanwhile, **When** the guest orders, **Then** nothing is saved: no order, no reservation, no used code, no payment. The cart stays, and the answer names the lines.
3. **Given** something that is missing, such as the shipping method, **When** the guest orders, **Then** the answer says what.
4. **Given** the last piece, **When** 20 guests order it at the same moment, **Then** one of them gets it.
5. **Given** an order that costs nothing, **When** the guest orders, **Then** no payment is needed.

---

### User Story 2 - Pay what was shown (Priority: P1)

The guest sends the total that the page has shown. If it is another one now, nothing is ordered.

**Why this priority**: prices change at any time, and nobody may pay more than they have agreed to.

**Independent Test**: a price, a cart and a promotion that change between looking and ordering.

**Acceptance Scenarios**:

1. **Given** a price that has changed, **When** the guest orders with the old total, **Then** the order is refused, and the answer has the new total.
2. **Given** a cart that changes in another window at the same moment, **When** the guest orders, **Then** the order has exactly the goods whose total was checked, or there is none.
3. **Given** a request whose answer was lost, **When** the client sends it again, **Then** it gets the first answer. There is one order, although the cart is empty now.

---

### User Story 3 - Read an order (Priority: P2)

The guest and the staff can read the order as it was bought.

**Why this priority**: it is needed to show a result, but the first two are the order itself.

**Independent Test**: a product that changes after the order.

**Acceptance Scenarios**:

1. **Given** an order, **When** staff change the name and the price of its product, **Then** the order still shows the old ones.
2. **Given** an order of one guest, **When** another guest asks for it, **Then** the answer is the same as for an order that does not exist.
3. **Given** orders, **When** staff read the list, **Then** the newest is the first.

### Edge Cases

- A code gets its last use from somebody else at the same moment: the order is refused, and nobody uses it 101 times.
- A tax or shipping company does not answer: 503, and nothing is saved.
- The program stops after saving: the order and its payment are there, and the job of Y1 finishes the payment.
- A card number instead of a token: refused, as in Y1.
- Goods that are not shipped: no shipping method is needed.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The order, its reservation, its used codes and its payment MUST be saved together, or nothing of it. The cart and the choices MUST be empty afterwards.
- **FR-002**: The caller MUST send the expected total. Another total MUST be refused, with the new one in the answer.
- **FR-003**: The goods of the order MUST be those of the checked total.
- **FR-004**: Shipping and tax MUST be asked before the transaction. A transaction MUST NOT wait for a company.
- **FR-005**: The same request again MUST get the first answer, also if the cart is empty or a price has changed meanwhile.
- **FR-006**: An order MUST have an email address, a name, a street and a city. The country and the postcode MUST be those of the totals.
- **FR-007**: An order MUST keep its own copy of names, article numbers, prices, discounts, shipping, tax and total. They MUST add up.
- **FR-008**: Only the buyer and staff with a permission MUST be able to read an order. Personal data MUST NOT be in a log, the change log or a job.
- **FR-009**: Each order MUST have a number for people that does not say how many orders the shop has.
- **FR-010**: New orders MUST be in the change log.

### Key Entities

- **Order**: what a buyer has bought, for how much, and where it goes. In this spec, it is always pending.
- **Order line**: a copy of a variant with its price, discount and tax.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: While 200 buyers order from a stock of 50 pieces, exactly 50 are sold, and no order is without its goods.
- **SC-002**: In at least 1,000 random orders with changes at the same moment, each order adds up and has the total that its buyer has sent.
- **SC-003**: An order with 20 lines takes less than 150 ms in 99 of 100 cases, without the companies outside.

## Assumptions

- The result of the payment confirms or cancels the order in O2. Until then, a pending order keeps its goods.
- Emails to the buyer come later.
- The billing address is the shipping address. Another one comes with customers (U1).
- Guests are recognised by the header `Visitor`, as in the cart.
