# Feature Specification: Guest cart after sign-in

**Feature Branch**: `061-cart-after-sign-in`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: A2. **Needs**: A1 (cart lines), U1 (customer accounts)

**Input**: User description: "Guest and customer carts join in a predictable way."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The cart comes along (Priority: P1)

Anna fills a cart without signing in. To pay, she signs in. Her cart is still full.

**Why this priority**: without it, the cart looks empty just before she pays.

**Independent Test**: fill a cart as a guest, sign in, and look at the cart of the customer.

**Acceptance Scenarios**:

1. **Given** a guest with a cart, **When** they register or sign in, **Then** the lines are in the cart of the customer, and the cart of the guest is empty.
2. **Given** a customer with a mug in the cart from last week, **When** they sign in with a shirt in the cart of the guest, **Then** the cart has the mug and then the shirt.
3. **Given** 2 mugs in the cart of the customer and 3 in the one of the guest, **When** they sign in, **Then** there are 3 mugs, and not 5.
4. **Given** a wrong password, **When** somebody tries to sign in, **Then** the cart of the guest stays as it is.

---

### User Story 2 - The choices come along (Priority: P2)

Anna has entered a coupon code and her postcode before she signs in.

**Why this priority**: she can enter them again, but a lost discount looks like a mistake of the shop.

**Independent Test**: choose as a guest, sign in, and look at the total.

**Acceptance Scenarios**:

1. **Given** a guest with an address, a shipping method and codes, **When** they sign in, **Then** the total of the customer has them.
2. **Given** a customer with an address from last week, **When** they sign in after entering a code as a guest, **Then** the total has the old address and the new code.

### Edge Cases

- Carts in several channels: each joins the one of the same channel.
- Together more than 100 lines: the cart of the customer is filled up, and the rest stays with the guest. Signing in always works.
- Somebody signs in while another tab adds a line: the line is in one of the two carts, and never lost.
- A customer who is signed in signs in as somebody else: nothing moves, because it is not the cart of a guest.
- After signing out, the visitor has an empty cart, and the customer keeps theirs.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a guest registers, signs in or chooses a new password, the lines of their carts MUST move to the carts of the customer, channel by channel.
- **FR-002**: The lines of the customer MUST come first, and then those of the guest in their order.
- **FR-003**: If both have a variant, the larger number of pieces MUST count.
- **FR-004**: The limit of 100 lines MUST stay. Lines without room MUST stay with the guest.
- **FR-005**: A cart MUST NOT be a reason to refuse a sign-in.
- **FR-006**: What the guest has chosen for the checkout MUST replace the same choice of the customer. What the guest has not chosen MUST stay.
- **FR-007**: The carts, the choices and the sign-in MUST be saved together, or nothing of them.
- **FR-008**: Only the cart of a guest MUST move, and never the one of a customer, staff member or app. Every change MUST be in the change log.
- **FR-009**: Other modules MUST be able to move what belongs to a guest at the same moment.

### Key Entities

- **Guest**: the visitor whose text is in the request for signing in.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: While guests add lines and sign in at the same moment on two devices, no accepted line is lost.

## Assumptions

- **The larger number, and not the sum.** Whoever puts the same mug in the cart again as a guest usually wants it once. Nobody should pay for more than they see.
- The storefront sends the header `Visitor` when it signs somebody in, as it does for every guest. Without it, nothing moves.
- Rules for lines are not asked again, because no line gets more pieces than one of the carts already had.
- Orders of a guest stay with the guest. An address is not proven, so it must not open old orders.
- On a computer that several people share, the cart goes to whoever signs in.
