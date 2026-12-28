# HTTP Contract: Recover stuck orders

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## List stuck orders

`GET /v1/order/stuck`, with `order.view`. The oldest first, in pages.

Each entry has the fields of an order in the list of [orders](../../045-place-order/contracts/http.md), and `payment_now`, which is the payment as the module
`payment` shows it, or null if it is gone.

## Try one again

`POST /v1/order/purchases/12/recover`, with `order.edit`. The body is `{}`. It takes up to 20 seconds.

The answer is the same as for [the payment of the buyer](../../046-finish-order/contracts/http.md). `pending` means that there is still no result. For a finished
order, nothing changes.

- 404 if the order does not exist.
