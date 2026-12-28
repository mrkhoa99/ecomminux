# Research: Fulfil an order

## 1. The money first

**Decision**: sending a parcel first takes held money, waits up to 20 seconds for the result, and only then saves the parcel. **Rationale**: a hold can end by itself, and then the goods
would be gone without money. **Refused**: start the capture together with the parcel. A refusal would come after the goods have left.

If the money is taken and the parcel is then refused, for example because the shelf is empty, the order stays confirmed and paid. Staff send it later or cancel it. The lines are
checked before the money is taken, so this is rare.

## 2. Who knows what has left

**Decision**: `sales` offers a place, `sales.before_cancel`, and `fulfilment` refuses there. **Rationale**: `sales` works without `fulfilment`. **Refused**: a state "shipped" in the
order. With several parcels, it would need more states, and two modules would keep the same fact.

Both commands lock the order first, so a parcel and a cancellation cannot both succeed.

## 3. The list of open orders

**Decision**: `fulfilment` keeps the IDs of orders with something to send. A follower of `sales.order` adds and removes them, and each parcel does so too. **Rationale**: whether
something is left is known by `inventory`, and whether the order is confirmed by `sales`. **Refused**: ask both for all orders each time.

Every writer locks the order and calculates again, so an old change cannot bring an order back.

## 4. Left out lines

**Decision**: without `lines`, the parcel has everything that the order still holds at this location. **Rationale**: most orders are one parcel.

## 5. Back on the shelf

**Decision**: the correction of stock that exists, with the reason `returned`. The caller says whether the goods go on the shelf. **Refused**: a new reservation. The order is over.

## Results

On a MacBook, with PostgreSQL in Docker:

| What | Middle | 99% | Goal |
|---|---|---|---|
| Send a parcel with 20 lines, with a million old parcels | 8.7 ms | 14.8 ms | 50 ms |

500 random orders and 5 people at once: every piece is on the shelf, reserved or in a parcel exactly once, and no goods have left without money.

The tests found one mistake: lines with zero pieces were refused only after the money was taken. Now all lines are checked first.

17 deliberate breaks: 15 are noticed. Two change nothing that anybody can see. They remove a second look at the state of a cancelled order, which holds no stock anyway. An
18th showed that a lock was not needed, so it is gone.
