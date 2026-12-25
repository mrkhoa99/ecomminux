# Research: Markets and channels

## 1. Which module

- **Decision**: the module `catalog`, as in the map. The constitution allows only one module for each spec, and here the goal is which products are for sale where.
- **Not chosen**: a separate module `market`. Prices, tax and shipping would then not need the catalog to know a market. It is cleaner, but needs two specs: one for markets, and one for products in them. Moving the tables later is possible, but harder once other modules use them, so a maintainer should check this choice first.

## 2. Exceptions instead of a full list

- **Decision**: a setting is saved only if somebody chose it. Without one, the next level decides: channel, market, default.
- A shop with 100,000 products and 50 channels would otherwise have 5 million rows, and each new product or channel would need many more.
- **Not chosen**: both the market and the channel must say yes. Then "only on the website" needs a setting in every other channel.

## 3. Countries

- **Decision**: a list in the row of the market. A change of any market takes a lock on the table, and then looks for the same country in the others. Changes run one after another, and reads do not wait.
- Codes are those of ISO 3166-1, such as `FR`. They are checked against the full list, because `UK` for `GB` is a common mistake.

## 4. Two changes of the same products

- **Decision**: a change locks its products in the order of their IDs, so callers never wait for each other in a circle. Entries in the change log need this lock too.
- Only products whose setting really changes get an entry.

## 5. Results

Measured on 2026-12-25 with a release build, 100,000 active products, 10 markets and 50 channels.

| What | Goal | Result |
|---|---|---|
| A page of a channel that offers almost all products | 200 ms | 36 ms, the slowest of 950 |
| A page of a channel that offers 200 chosen products | 200 ms | 16 ms |
| All places of one product | 50 ms | 2 ms |
| Change 1,000 products in one request | 1 s | 12 to 45 ms |
