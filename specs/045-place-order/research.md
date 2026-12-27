# Research: Place an order

## 1. First the totals, then the transaction

**Decision**: a request has two steps. `prepare` calls `checkout::api::totals`, compares the total and looks up the names. The command then saves
everything. It locks the cart first, and refuses if its goods are not those of the totals.

**Rationale**: a company for shipping or tax can take seconds. In a transaction, it would hold the stock of everybody else.

A price that changes between the two steps does not matter: the buyer gets the total that they have seen, a moment after it was true.

## 2. A repeat is found before the totals

**Decision**: a new kind of endpoint in the kernel. It checks the permission and looks for the retry key. Only a new key is prepared. What
identifies the request is its input, not the prepared command.

**Rationale**: after the first order, the cart is empty. A repeat would fail in `prepare`, and the buyer would think that nothing was ordered. The
prepared command also has another total after a price change, so it cannot identify the request.

If `prepare` fails, the key is looked up once more, because the first copy of the request can have been saved meanwhile.

**Refused**: a command for the order that calls the totals inside the transaction (see 1), and an own table for repeats in this module, because other modules will need
the same.

## 3. The order of the locks

**Decision**: cart, order, stock, coupons, payment, choices.

**Rationale**: the lock of the cart stops a second order of the same cart early. The lock of a coupon that many share comes late, as `UseCoupons` asks for.

## 4. The number for people

**Decision**: nine symbols such as `K7M-2QX-94T`, from random bits, unique in the table. No vowels, so that no words appear, and no symbols that look
alike.

**Rationale**: a counter tells everybody how much the shop sells. With 24 symbols, there are 2.6 million million numbers. Nobody finds an order by guessing, and
the number alone opens nothing.

If a number is taken, another one is tried, up to five times.

## 5. A copy, not a link

**Decision**: the order has its own names, article numbers and amounts. The IDs of the product and the variant are there too, but nothing is read through them.

**Rationale**: an order is a document. The table checks that lines, discounts, shipping and tax add up to the total.

## 6. Who may read

**Decision**: the caller that has ordered is saved with the order. Buyers ask with the number, staff with the ID. For everybody else, the order does not exist.

**Rationale**: a number is on a parcel. It must not show an address.

## 7. The payment

**Decision**: the payment is started in the same transaction. This spec does not ask the provider. The job of Y1 does it after a minute.

**Rationale**: what follows from the answer is O2. Until then, asking at once would change nothing for the buyer.

An order that costs nothing has no payment.

## 8. Errors

**Decision**: something missing is 422 `cart` with a code for each reason. Another total is 422 `total` `changed`. Goods that are gone in the last moment are 422 `lines[0].quantity`,
with the place in the cart. A cart that has changed since the totals is 409.

## 9. Results

Measured on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs. The shop has 100,000 products and a million old orders.

| Goal | Result |
|---|---|
| SC-001: 200 buyers for 50 pieces | 50 orders, each with its goods. The others were told that there is not enough |
| SC-002: 1,000 random orders | 1,002 orders. All add up and cost what the buyer has sent. 1,321 were refused because of another price, and 435 because the cart changed at the same moment |
| SC-003: less than 150 ms for 20 lines | middle 13.9 ms, 99% 24.5 ms |
