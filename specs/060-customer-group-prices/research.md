# Research: Customer group prices

## A price list for a group

**Decision**: a list has a group or none. Everything else of a list stays: periods, quantities, and the lowest price counts.

**Rationale**: staff learn nothing new, and there is no second kind of price with its own rules.

**Refused**: a group price that always wins, also over a cheaper sale. A good customer would then pay more than a guest.

## Who finds out the group

**Decision**: `current_prices` gets the group, and `buyer_group` finds it from the caller.

**Rationale**: staff can ask for any group, and the calculation still depends only on its input. The group is read each time, and not kept in the session, so a
customer who is moved has the new prices at once.

## The index

**Decision**: only prices for everybody.

**Rationale**: with a price for each group, the index would be as many times larger as there are groups, and the response cache would need an answer for each. A
storefront shows the list, and asks for the prices of its variants if somebody is signed in.

**The downside**: a customer of a group sorts and filters by the prices for everybody. A variant with a price only for a group has no price in lists.

## The former price

**Decision**: past prices keep their group, and count only for it.

**Rationale**: a guest could never pay the group price, so it would be a wrong former price for them.

## A deleted group

**Decision**: its lists stay, and count for nobody. IDs are never used again.

**Rationale**: lists are never deleted, because their past counts. Refusing to delete a group that has ever had a list would keep every group for ever.
