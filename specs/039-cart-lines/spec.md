# Feature Specification: Cart lines

**Feature Branch**: `039-cart-lines`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: A1. **Needs**: P3 (prices), I1 (stock), F9 (HTTP), F11 (hooks). It also uses I2 (what is available)

**Input**: User description: "A guest can add, change and remove products."

## User Scenarios & Testing *(mandatory)*

A **cart** has what a buyer wants to order in one channel. A **line** is a variant with a number of pieces.

A line is a wish, not a promise. Prices and stock change while a cart waits, so the cart says at each look what is wrong now.

### User Story 1 - Fill a cart (Priority: P1)

A guest puts two shirts and a mug into the cart, changes the shirts to three, and removes the mug.

**Why this priority**: without a cart, nobody can order.

**Independent Test**: send all changes as a guest, also from many tabs at once, and read the cart.

**Acceptance Scenarios**:

1. **Given** a guest without a cart, **When** they add 2 shirts, **Then** they have a cart with this line.
2. **Given** 2 shirts in the cart, **When** the guest adds 1 more, **Then** the same line has 3.
3. **Given** a line, **When** the guest sets another number or removes it, **Then** the cart has that.
4. **Given** two guests, **When** each reads the cart, **Then** nobody sees or changes that of the other.
5. **Given** a product that the channel does not offer, **When** a guest adds it, **Then** this is refused, as if it did not exist.
6. **Given** two tabs that add something at the same moment, **When** both are saved, **Then** both count.

---

### User Story 2 - See what it costs, and what is wrong (Priority: P1)

The guest comes back a week later. The sale has ended, and only one mug is left.

**Why this priority**: a buyer must not learn this only after paying.

**Independent Test**: change prices, stock and products behind a cart, and read it.

**Acceptance Scenarios**:

1. **Given** a cart, **When** the guest reads it, **Then** each line has the price of now for its number of pieces, and its total.
2. **Given** 5 pieces of which 1 is available, **When** the guest reads the cart, **Then** the line says so, and still has 5.
3. **Given** a product that staff have archived, or that has no price any more, **When** the guest reads the cart, **Then** the line says that it cannot be bought.
4. **Given** a gift card, **When** the guest reads the cart, **Then** it needs no stock.

---

### User Story 3 - Rules of the shop (Priority: P3)

A shop allows two pieces of a new shoe for each buyer. A developer adds this rule in a module.

**Why this priority**: many shops have one such rule, but can begin without it.

**Independent Test**: a module with a rule refuses a change.

**Acceptance Scenarios**:

1. **Given** a module with this rule, **When** a guest adds a third piece, **Then** it is refused with the reason of the module, and the cart stays as it was.
2. **Given** a cart that breaks a new rule already, **When** the guest removes a line, **Then** this is never refused.

### Edge Cases

- The same request is sent twice because the answer was lost: it counts once (F5).
- One tab removes a line while another one changes its number: the second one learns that the line is gone.
- A line is removed twice: nothing happens the second time.
- The same guest in two channels: two carts, because prices and products differ.
- The channel closes: the cart cannot be read, and is there again when the channel opens.
- More than 100 lines, or more pieces than allowed after adding: refused, and the cart stays as it was.
- An app or an AI agent with a key can have a cart too: its own.
- Somebody fills the shop with carts: old ones go away by themselves.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody MUST be able to have one cart in each open channel, without signing in and without a permission. Nobody else MUST be able to read or change it.
- **FR-002**: Adding a variant that is in the cart already MUST add to its pieces. The channel MUST offer the variant.
- **FR-003**: The buyer MUST be able to set the pieces of a line, remove a line, and empty the cart. Removing MUST always be possible.
- **FR-004**: A cart MUST have at most 100 lines, and a line 1 to 100,000 pieces.
- **FR-005**: Changes at the same moment MUST all count. After each change, the answer MUST have the number of lines and pieces.
- **FR-006**: Reading MUST give the lines in the order in which they were added, each with the price of now for its pieces, and the total.
- **FR-007**: Reading MUST say for each line whether it can be bought now, or why not: not for sale, no price, or not enough pieces, with the number that is available. Neither a cart nor a look at it reserves anything.
- **FR-008**: A module MUST be able to refuse a new or larger line, with a reason.
- **FR-009**: Another module MUST be able to read the lines of a cart in its own transaction, so that no change comes in between. Every change MUST be in the change log.
- **FR-010**: A cart that nobody has changed for 90 days MUST go away by itself.

### Key Entities

- **Cart**: belongs to one buyer in one channel.
- **Line**: a variant and its pieces.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After random changes of one cart from 10 callers at the same time, no accepted change is lost.
- **SC-002**: A cart with 100 lines is read within 50 ms, and a line is added within 20 ms, in 99 of 100 cases, in a shop with 1,000,000 carts and 100,000 variants.
- **SC-003**: No request of a guest shows or changes anything of another cart.

## Assumptions

- Discounts, shipping, tax and the sum of the cart come with A3. Coupon codes too.
- A guest who signs in keeps the cart with A2.
- The buyer learns how many pieces are left only if the cart has more. Somebody could use this to find out the stock. Hiding the number would not stop that, because one can try different numbers.
- Names and images come from the requests for products, which know the language.
- A limit for how many requests one visitor can send comes with F20.
- Bundles and lines with a text of the buyer, such as an engraving, can come later.
