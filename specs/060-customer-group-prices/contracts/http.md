# HTTP Contract: Customer group prices

Only what is new. The rest is in the contracts of specs 032 and 034.

| Request | New |
|---|---|
| `POST /v1/admin/pricing/price-lists` | `"group": "2"`. Without it, the list is for everybody. An unknown group is 422 |
| `GET /v1/admin/pricing/price-lists` | Each list has `group`, or `null` |
| `GET /v1/admin/pricing/markets/{market}/variants/{variant}/price` | `?group=2` for a customer in this group. Without it, for a guest. An unknown group is 404 |
| `GET /v1/pricing/channels/{channel}/prices` | With the session of a customer, the prices of their group. The fields are the same |

The cart and the totals also have the prices of the group.
