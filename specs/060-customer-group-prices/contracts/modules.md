# Contract for modules: Customer group prices

- `pricing::api::current_prices(database, market, group, asked, at)`: `group` is new. `None` is the price for everybody.
- `pricing::api::buyer_group(database, caller)`: the group whose prices a caller pays. `None` for a guest and for staff.
- `promotion::api::discounts(database, market, group, lines, codes, at)`: `group` is new.
- `PriceContext::group`: for rules at `pricing.unit_price`. `None` for a guest and in lists of products.
- `price_offers` and `price_changes`: only prices for everybody.
- `customer::api::group_exists(db, group)`.

Never show a price of a group to somebody else.
