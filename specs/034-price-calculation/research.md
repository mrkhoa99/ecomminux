# Research: Price calculation

## 1. Where rules work

**Decision**: on the price of one piece, after the lowest price was chosen, and before the total.

**Rationale**: lists show the price of one piece, so a rule for the total could not be shown there. Choosing first means that a rule sees one price, and not all of them.

**Refused**: a rule for each candidate. The order of two prices could change, and nobody could explain which list counted.

## 2. The same price in lists

**Decision**: the periods for the index go through the rules too. `price_offers` reads the prices, and `PriceOffers::periods` needs the rules to give them, so nobody can forget them.
The index has the finished prices, as before.

**Consequences**: a rule cannot get the time or the list, because the index has only periods with prices for one piece. After a change of the rules, the index must be built again with
`index rebuild`. The program cannot notice this itself, because a rule is code.

## 3. Reasons that nobody can leave out

**Decision**: a rule gets a `Calculated`, and changes it with `change(price, reason)`. This adds the reason. Only `pricing` can make a new one, and nobody can remove a reason.

**Rationale**: with a plain price as the value, a module could change it without a word. The names of the modules are not enough, because one can have several rules.

If the price stays the same, no reason is added.

## 4. The former price

**Decision**: it goes through the same rules, with the same input.

**Rationale**: it is compared with a price that went through them. If a shop rounds to 5 cents, buyers paid the rounded price before, too. The platform does not know which rules a shop had
30 days ago. The guide says so.

## 5. What shoppers get

**Decision**: a public endpoint in `pricing` for up to 100 variants of a channel. Variants that are not for sale there are `null`, as those without a price.

**Refused**: 404 for them, because a visitor could find out which variants will come. The response cache, because the answer changes with quantities, and few requests would be the same.

## 6. One function for modules

**Decision**: `current_prices` stays the only function for the price of a line. It takes the `Database`, because the rules are there, and its answer has the total and the reasons.

Nobody outside this repository uses it yet, so it can change without a second function.

## 7. Results

Measured on a laptop with a release build: 100,000 variants, 20 running lists with 100,000 prices each. PostgreSQL ran in a container with 2 processors.

| What | Time | Goal |
|---|---|---|
| 100 prices with 2 rules | middle 4.6 ms, 99% within 8.0 ms | 20 ms (SC-002) |
| 27,000 random lines, 9,000 of them with rules | all as a simple program | SC-001 |
| The index at random moments, with 2 rules | all as the calculation | SC-003 |
