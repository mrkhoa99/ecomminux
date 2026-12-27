# Research: Shipping rates

## 1. The weight of a variant

**Decision**: a table of the module `shipping` with whole grams. C2 left open whether it is an attribute of the catalog.

**Rationale**: staff can archive an attribute, and its unit is only a text. Changing kg to g there would make every parcel a thousand times cheaper.
Whole grams need no rounding.

**Refused**: an attribute that staff choose in the settings of shipping. It needs a unit with a number, rules for changes in the catalog, and a check for each value.

## 2. A missing weight

**Decision**: methods whose price depends on the weight are not offered. A method with one price for any weight still is.

**Rationale**: zero grams would give the cheapest price for a sofa. A small shop with one price for all never has to enter a weight.

## 3. Places

**Decision**: countries, and how a postcode begins. A method can be only for some of these, or for all except some.

**Rationale**: it covers islands and regions, and staff can read it. **Refused**: ranges from one postcode to another. They do not work for letters, as in the United Kingdom.

## 4. What counts for "free from"

**Decision**: only what is shipped. Otherwise a gift card for EUR 100 would make shipping of a mug free.

The caller gives the value of each line, so that the checkout can use the price after discounts without a change here.

## 5. The whole calculation is a service

**Decision**: `shipping.rates` gets the market, the address and what is shipped, and gives back the methods. It is the first real replaceable service (F12).
A module can ask a company, or change the own answer, because the own implementation is public.

**Not in a command**: it can take seconds, so it must run before the transaction of an order. It takes a `Database` and not a `Tx`, so that nobody can do it wrong.

**The answer is checked**: the currency, no price below zero, each code once, and at most 50 methods. A wrong answer is a mistake of the module, so the caller gets no
details, and the log says what is wrong.

## 6. The order of methods

**Decision**: the cheapest first, then by code. **Refused**: a number for the place. Nobody has asked for it, and it can come later.

## 7. Results

Measured on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs. The shop has 100,000 variants.

| Goal | Result |
|---|---|
| SC-001: 10,000 random requests | All are as in the simple calculation. Each reason was there more than 500 times |
| SC-002: 100 lines and 100 methods within 50 ms | middle 4.6 ms, 99% 5.9 ms, over 1,000 requests. It includes the prices of the lines |
| SC-003: 10 callers | 100 changes, none lost |
