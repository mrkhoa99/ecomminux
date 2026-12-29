# Research: Channels by their code

## One type

**Decision**: `ChannelCode`, a text of its own type in `catalog::api`. `open_market` and `open_channel` take it and give the ID back.

**Rationale**: with a plain text, a module could forget to look it up. With the type, the compiler finds every place that still expects an ID.

## The default

**Decision**: the input for the product search and its counts has the channel as an optional parameter, and without it `default` counts. Where it is a part of the address, it stays required.

**Rationale**: the order and the cart then always say where they belong.

**Refused**: the channel of a header or of the domain. Answers would depend on something that nobody sees in the address, and a cache could mix them up.

## Unknown codes

**Decision**: 404, the same as for a closed channel.

**Refused**: the default channel instead. A mistake in a code would show another shop, with other prices.

## First rows

**Decision**: a migration adds them, only if there is no market and no language.

**Rationale**: a set-up command can be forgotten.

**What it costs**: about 23 test files expect an empty shop and the ID 1 for their first market. Their support code removes the first rows, in one line each. One new test uses a shop as it really begins.

## The currency of a market

**Decision**: staff can change it while nothing relies on it. The module `catalog` does not know prices. So it asks at the place `catalog.before_change_currency`, and pricing, promotion, shipping and sales refuse if they have an amount in this market.

**The hard case**: somebody saves the first price at the moment of the change. Every command that saves an amount reads the market in its transaction. So the change takes an exclusive lock on the table of markets, which waits for all of them, and then asks again. It waits 3 seconds at most, because the shop cannot read markets meanwhile. It asks once before the lock too, so that a wrong request does not stop an open shop.

**Refused**: a currency that never changes, with USD at first. A shop in Europe could never use its default channel.

## Countries

**Decision**: a market can be for the rest of the world. It has every country that is in no other market. At most one market can be this, and in a new shop it is `default`.

**Rationale**: a list with all countries would block the first other market, because a country is in at most one.

## Answers

**Decision**: where an answer has the ID of a channel today, such as an order, it has the code. Lists of staff have both.

## Measurements

250 markets with 1,000 open channels, each looked up once, in two runs (`a_code_is_as_fast_as_an_id` in `modules/catalog/tests/speed.rs`). The build was not optimised, and the computer was busy in the second run:

| Run | Middle by ID | Middle by code | 99% by ID | 99% by code |
|---|---|---|---|---|
| 1 | 0.771 ms | 0.773 ms | 1.99 ms | 2.07 ms |
| 2 | 1.089 ms | 1.095 ms | 12.69 ms | 13.17 ms |

So SC-003 is met.

## Deliberate breaks

27 mistakes were put into the code, one at a time. The tests noticed 22 at once. Two did not compile and were written again. Three were not noticed: an ID that works as a code, an email for a channel that has closed, and kept pages after a new currency. Each has a test now, and all 27 are noticed.

## Comparison with the spec

SC-001 first said 3 requests. A product must also be made active, and the market and the channel are opened one by one, so it is 5.
