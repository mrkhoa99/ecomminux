# Research: Customer addresses

## Choosing at the checkout

**Decision**: the storefront sends the fields of the chosen address, as it does for an address that somebody types.

**Rationale**: the checkout and the order need no change, and there is one way for guests and customers. An order must keep a copy anyway.

**Refused**: sending the ID of the address. The checkout and the order would then need the module `customer` for this, and an address that is deleted between the two
steps would be one more thing that can go wrong.

## One usual address

**Decision**: always exactly one, if there are any. An index in the database makes a second one impossible.

**Rationale**: a storefront never has to ask what to fill in. After it is deleted, the oldest of the others is it, because that is easy to foresee.

**The version** of an address does not change when it stops being the usual one. Otherwise, choosing one address would refuse an edit of another.

## The same rules as an order

**Decision**: the limits are written again in `customer`, and a test in `sales` places an order with the longest address that can be saved.

**Rationale**: `customer` cannot ask `sales` or `shipping`, because they need `customer`. If one of them changes, the test fails.
