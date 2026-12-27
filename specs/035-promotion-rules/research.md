# Research: Promotion rules

## 1. Which promotions count together

**Decision**: a promotion has the setting `combines`, which is off at first. Either all with it count, or a single one without it. The larger discount wins.

**Rationale**: staff who set nothing never give two discounts by accident. The buyer always gets the better result, so nobody has to understand numbers for priority.

**Refused**: numbers for priority, as many shops have. Staff must know all other promotions to choose one. Trying all combinations: with 20 promotions there are a million.

## 2. The order

**Decision**: free pieces, then percentages, then amounts, and the older first.

**Rationale**: the parts of free pieces are whole pieces, so they must see the full price. A percentage before an amount is better for the buyer, and is what most people expect of
"10% off, and EUR 5 for you".

## 3. Free pieces

**Decision**: of all pieces of the promotion, each full group of bought and free ones has free ones, and those are the cheapest of all. The value is what the line costs with all pieces, less
what it costs without the free ones. So buyers pay exactly the price of the other pieces, also with prices such as EUR 0.0125.

A piece that is free does not count for the next promotion with free pieces. The bought ones do. Staff allow this only with `combines`.

## 4. Parts on each line

**Decision**: a percentage and an amount are calculated once for all lines, and split by what each line still costs.

**Rationale**: tax (T1) and refunds (Y3) need the discount of each line. Rounding each line would not give 10% of the cart. A part can never be larger than its line, because the whole is not larger
than all lines.

## 5. Deleted categories

**Decision**: the IDs stay in the promotion. It is only for all products if staff have named none.

**Rationale**: otherwise, deleting a category could make the whole shop cheaper.

## 6. IDs in the row

**Decision**: products and categories are two arrays in the row, not tables.

**Rationale**: they are always read and replaced together with the promotion, and nobody asks for the promotions of a product. The query gives back only the IDs that are in the cart.

## 7. Results

Measured on 2026-12-27 on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs. The shop has 100,000 products in 1,000 categories on 10 levels.

| Goal | Result |
|---|---|
| SC-001: 10,000 random carts | 12,500 carts, about 8,200 of them with a discount. All are as in the simple program |
| SC-002: 100 lines and 100 promotions within 50 ms | middle 11.3 ms, 99% 15.0 ms, over 1,000 carts. It includes the prices |
| SC-003: 10 callers | 100 changes, none lost |
