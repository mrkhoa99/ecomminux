# HTTP Contract: Fulfil an order

## Send

`POST /v1/admin/fulfilment/orders/{order}/parcels`, with `fulfilment.send`:

```json
{"location": "1", "lines": [{"variant": "7", "quantity": 2}], "carrier": "DHL", "tracking": "JD01"}
```

Without `lines`, everything that the order still holds there. The answer is `{"id": "3"}`.

| Problem | Status |
|---|---|
| Nothing is left there | 422 `lines` `nothing_left` |
| More than the order holds there | 422 `lines[0].quantity` `not_reserved` |
| Fewer on the shelf | 422 `lines[0].quantity` `not_enough` |
| The order is not confirmed, or its money is not there | 409 |

## Correct, and back

- `PUT /v1/admin/fulfilment/parcels/{parcel}` with `carrier` and `tracking`, and `fulfilment.send`.
- `POST /v1/admin/fulfilment/parcels/{parcel}/return` with `{"restock": true}`, and `fulfilment.send`. A second time: 409.

## Read

- `GET /v1/admin/fulfilment/open-orders`, with `fulfilment.view`: a list of orders, the oldest first.
- `GET /v1/admin/fulfilment/orders/{order}/parcels`, with `fulfilment.view`: `parcels`, and `to_send` with `variant`, `location` and `quantity`.
- `GET /v1/fulfilment/my-orders/{number}/parcels` for the buyer: only `parcels`, without the location.

## Changes

Cancelling an order with a parcel that is away: 422 `order` `parcel_away`.
