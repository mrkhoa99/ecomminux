# Research: Capture and refund

## 1. One table for both directions

**Decision**: `payment.move` with the kind `capture` or `refund`. **Rationale**: both have an amount, a key, a state, and the same questions after a crash.
**Refused**: sums in the payment. They cannot say which request is still open.

## 2. Open refunds count

**Decision**: a refund counts from the moment when it is saved, and only a refusal gives the amount back. **Rationale**: without an answer, the money may be gone.
**Refused**: count it when it is done. Two employees could then refund twice.

## 3. The lock

**Decision**: new moves lock the row of the payment. A result locks only its own move. **Rationale**: a result never makes the sum larger, so it needs no lock of the payment.

## 4. Hold first, or take at once

**Decision**: the provider says which. It is saved with each payment. **Rationale**: a provider can change its mind later, but old payments cannot. Payments from before Y3 count
as taken. The state `approved` keeps its meaning for orders: the shop can ship.

## 5. One capture

**Decision**: one for each payment, all or a part. A refused one can be tried again. **Rationale**: many companies allow only one. **Refused**: several captures. They come if a
shop needs them for parcels.

## 6. By hand

**Decision**: for payments that staff have received, a refund is done at once. **Rationale**: nobody can be asked. The reference says where to find it.
