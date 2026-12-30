# Show times

An order at 0:30 in Paris is from the day before in UTC. This guide shows how a customer sees the right date. It is for staff, and for developers of
storefronts and modules.

## Set the time zone

A market has a time zone, which is UTC at first. A channel has that of its market, or its own. The key needs `catalog.manage_markets`:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/markets/1 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: zone-1" -H "Content-Type: application/json" \
  -d '{"version": "2", "time_zone": "Europe/Paris"}'

curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/channels/tokyo_web \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: zone-2" -H "Content-Type: application/json" \
  -d '{"version": "1", "time_zone": "Asia/Tokyo"}'
```

- Use a name from the [IANA list](https://en.wikipedia.org/wiki/List_of_tz_database_time_zones), and not `+01:00`. Only a name knows when the clock changes.
- An empty text gives a channel the time zone of its market again.
- **Set it before the first order.** A later change counts for new orders only.

## In a storefront

Each time comes twice, and the record says in which time zone:

```json
{"created_at": "2026-12-30T23:30:00Z", "created_at_local": "2026-12-31T00:30:00+01:00", "time_zone": "Europe/Paris"}
```

- **Show the one with `_local`**, and do not change its time zone. Many functions for dates use the time zone of the browser if you do not name one.
- Sort and compare with the other one, which is always in UTC.
- Words such as "31 December" depend on the language, so they are the work of the storefront:

```js
new Intl.DateTimeFormat("fr", { dateStyle: "long", timeZone: order.time_zone }).format(new Date(order.created_at));
```

| What | Time zone |
|---|---|
| Orders, parcels, downloads | That of the channel when the order was placed. It never changes |
| Payments of an order | The same |
| Invoices and credit notes | That of the market when the document was written. It never changes |
| Everything else, such as the audit record, prices and promotions | UTC |

What is older than this version has no time zone of its own. Such an order shows the time zone that its channel has now. Its payment, invoice and credit notes show UTC, as before.

## In a module

Save the moment as `timestamptz`, and show it with the one function that all modules use:

```rust
use ecomminux_kernel::api::{LocalTime, Time};

let sent_at_local: LocalTime = sent_at.local(&order.summary.time_zone);
```

Something without an order has the time zone of `catalog::api::open_channel`, `channel_places` or `market_time_zone`. If its date must never change, save the time
zone next to it.

`LocalTime` is only for showing. Never calculate with it or save it.
