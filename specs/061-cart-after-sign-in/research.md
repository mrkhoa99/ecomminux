# Research: Guest cart after sign-in

## When the carts join

**Decision**: in the transaction of the sign-in.

**Rationale**: the request already has both, the visitor and the customer. The storefront has nothing to do, and the first look after it is right.

**Refused**: an endpoint for joining. A storefront can forget it, and it would need the text of the visitor in the body. Also refused: a job after the sign-in, because
the cart would be empty for a moment.

## How a module takes part

**Decision**: a list of functions, as for settings and delivery kinds. Each gets the transaction.

**Rationale**: a check hook can only read. A service has only one implementation, and here are two modules.

**The price**: a function that fails stops the sign-in. So it may only fail for reasons such as a lost database.

## The same variant in both carts

**Decision**: the larger number of pieces.

| Way | 2 at home, 3 as a guest | 1 at home, the same 1 again as a guest |
|---|---|---|
| Sum | 5 | 2. Nobody wanted that |
| The guest | 3 | 1 |
| **The larger** | 3 | 1 |

The guest's number alone would lose pieces if there were more at home. With the larger one, no line has more than a rule at `cart.before_change_line` has allowed,
so the rules are not asked again. A refusal there would stop the sign-in.

## Choices for the checkout

**Decision**: what the guest has chosen wins, because it is newer. The country and the postcode belong together.

## Locks

The account is locked first, then the carts of the guest by channel, then those of the customer. Two devices of one customer wait for each other at the account. A
request that adds a line for the guest holds the same cart, so it comes before or after the move.
