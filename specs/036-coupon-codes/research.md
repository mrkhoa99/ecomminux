# Research: Coupon codes

## 1. A promotion needs a code, and this never changes

**Decision**: `needs_code` is set when a promotion is added, like the market.

**Rationale**: `PUT` takes away what is missing. If a client forgets `needs_code`, "50% off for one person" would be for everybody.

**Refused**: a promotion needs a code as soon as it has one. Between the two requests it would be for everybody.

## 2. Counting uses

**Decision**: the coupon has the number of uses, and each use is a row with the order. Whoever uses a code locks its row until the order is saved. If it has several codes, it locks them in the order of their IDs.

**Rationale**: a second order waits for the first one, and then sees whether a use is left. If the first one fails, its use was never there. Nothing can be forgotten after a crash.

**Cost**: orders with the same code are saved one after the other. An order takes some milliseconds, so this is enough for hundreds of orders in a second. The cart does not lock anything.

**Refused**: reserving a use when a buyer enters a code. Most carts are never ordered, so somebody would have to clean up, and good buyers would see "used up".

## 3. The same order twice

**Decision**: the order and the coupon are the key of a use. The second time, nothing happens, also if the code is used up or stopped in between.

**Rationale**: O3 will repeat steps after a crash.

An order keeps its discounts (O4). If it calculated them again, it could see that its own use was the last one.

## 4. What a visitor learns

**Decision**: a cart names the promotion of a code only if the code is right. The answer for staff has the exact reason why a code does not count.

**Rationale**: the cart (A1) decides what visitors see. It also limits how often they can try.

## 5. Results

Measured on 2026-12-27 on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs.

| Goal | Result |
|---|---|
| SC-001: 200 orders at once for 100 uses | exactly 100 succeed. 600 random orders, failures and returns at the same time: the numbers are always right |
| SC-002: a cart within 50 ms | middle 12.8 ms, 99% 20.7 ms, over 1,000 carts with 10 codes, 100 lines and 100 promotions for everybody. The shop has 100,000 codes |
| SC-003: 10,000 random carts with codes | 12,500 carts. All are as in the simple program |
