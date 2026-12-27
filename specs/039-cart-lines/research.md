# Research: Cart lines

## 1. Whose cart

**Decision**: a cart belongs to the caller of the request and a channel. For a guest, that is the header `Visitor` of F9.

**Rationale**: the text of a visitor cannot be guessed, and the platform saves only its fingerprint. The caller is also the same in the audit record. Customers (U1) become callers too, so A2 only has to join two carts.

**Refused**: a secret in the address of each cart. Addresses are in logs and in the history of browsers, and the saved answers for retries would have the secret too.

**Refused**: a numbered cart that anyone can ask for. One could read the carts of all others.

## 2. Wishes

**Decision**: adding checks only whether the channel offers the variant. Price and stock are checked when the cart is read, and again when it is ordered (O1).

**Rationale**: both can change a second later. A client must show such a problem in the cart anyway, so it is one place and not two. The wish is not lost either: if new stock arrives, the line is good again.

## 3. Two tabs

**Decision**: each change locks the row of the cart. "Add" adds to what is there. "Set" sets the number, and the last one counts.

**Rationale**: a version would refuse the second tab, although the buyer wants both. For "set", the buyer has just typed the number, so the last one is right.

## 4. Old carts

**Decision**: whoever gets a new cart also deletes up to 10 that nobody has changed for 90 days. It leaves out those that somebody else holds.

**Rationale**: it needs no program that runs at night, which comes with F14. If more carts come in than go out, up to ten times as many go.

## 5. Results

Measured on a MacBook, with a PostgreSQL that may use two processor cores, 1,000,000 carts and 100,000 variants. In 99 of 100 cases:

| What | Goal | Result |
|---|---|---|
| Adding a line | 20 ms | 5.0 ms (middle: 3.1 ms) |
| Reading a cart with 100 lines | 50 ms | 5.6 ms (middle: 3.9 ms) |
