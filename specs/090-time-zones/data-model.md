# Data model: Time zones for markets and channels

| Column | Meaning |
|---|---|
| `catalog.market.time_zone` | Never null, `UTC` at first |
| `catalog.channel.time_zone` | Null: that of the market |
| `sales.purchase.time_zone` | That of the channel when the order was placed. Null for an order from before |
| `payment.payment.time_zone` | From whoever started the payment. Null for one from before, which shows UTC |
| `invoicing.document.content` | Has `time_zone`. It is missing in a document from before, which shows UTC |
