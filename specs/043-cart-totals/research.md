# Research: Cart totals

## 1. Where it lives

**Decision**: a new module `checkout`. It needs the cart, promotions, shipping and tax.

**Rationale**: the cart needs none of them, so a shop can have a cart without tax or shipping. The address is about paying, not about what is in the cart.

## 2. One source for the money

**Decision**: the values of the lines come only from the answer of the promotions. The cart module says which lines can be bought.

**Rationale**: both look up prices. A price can change between the two, and then lines and sums would not fit together.

The order of the calculation:

1. The cart gives the lines and their problems.
2. The promotions give the price and the discount of each line.
3. Shipping gets the values after discounts, so "free from EUR 50" means what the buyer really pays for the goods.
4. Tax gets the same values and the price of the chosen method. It gives what the buyer pays.

## 3. No sum before everything is known

**Decision**: `shipping`, `tax` and `total` are empty until they are known. The goods and the discount are always there.

**Rationale**: a total without shipping looks like a promise. A client can show "plus shipping" next to the goods.
**Refused**: taking the cheapest method. The buyer would choose without noticing.

## 4. What is missing

**Decision**: a list of words, such as `address` and `shipping_method`. An order is possible if it is empty.

A country without tax rates is a mistake of the shop, not of the buyer. The buyer gets the word `tax`, and the log of the server has the reason.

## 5. How choices are saved

**Decision**: one row for each buyer and channel, with a request for each kind of choice. The last one wins, and there are no versions.

**Rationale**: only one person changes them, and each choice is a whole. Two tabs that change different choices do not disturb each other, because each request changes only its own columns.

A method is saved without asking whether it fits. It can stop fitting at any time, so each look must check it anyway.

## 6. The rules for codes, postcodes and methods

**Decision**: the modules that own them offer their checks: `promotion::api::read_codes`, `shipping::api::is_postcode` and `is_method_code`.

**Rationale**: with a copy of a rule here, something could be saved that the other module refuses at each look.

## 7. Results

Measured on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs.

| Goal | Result |
|---|---|
| SC-001: 10,000 random carts | All add up, and are as in the simple calculation. 4,603 could be ordered, and in the others something was missing |
| SC-002: 100 lines within 100 ms | middle 10.5 ms, 99% 14.8 ms, over 1,000 reads with two discounts and two tax rates. The shop has 100,000 variants and 100,000 other buyers |
| SC-003: other buyers | Two guests, an app and a caller without the header never see or change a choice of another one |
