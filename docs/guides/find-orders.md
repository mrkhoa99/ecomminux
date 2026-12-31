# Find orders, and add them up

This guide is for developers of clients and agents. You need a key with `sales.view`.

**Find orders**, the newest first:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/admin/sales/orders?from=2026-12-01&until=2026-12-31&state=pending"
```

| Filter | Finds |
|---|---|
| `find` | One order by its complete number, or all orders of a complete email address |
| `state` | `pending`, `confirmed` or `cancelled` |
| `from`, `until` | The orders of these days. Both days count |
| `guest` | `1` for guests, `0` for customers |
| `customer` | All orders of this account, by its ID. An email address also finds orders that somebody else has placed with it |

All filters work together.

**Add orders up.** The sums are not prepared before: each answer comes from the orders of now. Choose the days, and what the lines have in common:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/admin/sales/sums?from=2026-12-01&until=2026-12-31&by=week,product"
```

```json
{
  "lines": [
    {"currency": "EUR", "by": {"product": "7", "week": "2026-11-30"}, "name": "Blue mug", "orders": 2, "quantity": 4,
     "total": {"amount": "30.50", "currency": "EUR"}}
  ],
  "more": false
}
```

`by` has one or two of `day`, `week`, `month`, `state`, `channel`, `country`, `guest` and `product`. Without it, there is one line for each currency.

## Good to know

- **A day is the day that the order shows**, in the time zone of its shop. An order at 23:30 UTC on Monday is an order of Tuesday in Paris.
- Without `state`, only confirmed orders count. With `by=state`, all of them do.
- Currencies are never added up. Do not do it either.
- Money that was given back is not subtracted.
- With `product`, `total` is only what these products cost after discounts, without shipping. So its lines do not give the sum of the orders.
- At most 366 days, and 1,000 lines. If `more` is `true`, ask for fewer days or set `limit`.
- An agent should ask for sums, and never add up a list of orders by itself.
