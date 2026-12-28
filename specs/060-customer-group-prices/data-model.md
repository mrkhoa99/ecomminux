# Data Model: Customer group prices

| New column | Meaning |
|---|---|
| `pricing.price_list.group_id` | The group of the module `customer`. Null for everybody. It never changes |
| `pricing.past_price.group_id` | Who could pay this price. Null for everybody |

Lists and past prices from before are for everybody.
