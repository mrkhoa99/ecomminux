# HTTP Contract: Payment providers

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `payment.view` is needed to read, and `payment.edit` to change. Only the methods of a
channel are for everybody.

## Methods of a channel

`GET /v1/payment/channels/eu_web`

```json
{"methods": [{"provider": "test", "name": "Test card", "test": true}]}
```

The list is empty if staff have not set any. 404 for an unknown or closed channel.

## Providers of the shop

`GET /v1/admin/payment/providers`

```json
{"providers": [{"provider": "test", "description": "Takes no money. For trying the shop", "test": true}]}
```

## Methods of a market

`PUT /v1/admin/payment/markets/1` replaces all of them. The first time, there is no `version`.

```json
{"version": "1", "methods": [{"provider": "test", "name": "Test card"}]}
```

```json
{"version": "2"}
```

`GET` gives `{"market": "1", "version": "2", "methods": [...]}`.

| Error | When |
|---|---|
| 422 `market`: `unknown` | |
| 422 `methods`: `too_many` | More than 20 |
| 422 `methods[0].provider`: `unknown`, `repeated` | Not in the shop, except if it was in the list before. The same one twice |
| 422 `methods[0].name`: `invalid` | Not 1 to 100 characters |
| 404, 409 | A version, but no methods. No version although there are methods, or changed since they were read |

## Try a payment

`POST /v1/admin/payment/trials`. A worker makes the payment a moment later.

```json
{"market": "1", "provider": "test", "token": "approve", "amount": {"amount": "12.00", "currency": "EUR"}}
```

```json
{"id": "7"}
```

| Token | Result |
|---|---|
| `approve` | approved |
| `decline`, `not_enough_money`, `wrong_details`, `expired` | declined |
| `timeout` | Approved, but the answer is lost. After about half a minute, the shop finds out |
| `confirm` | Waits for the buyer, and is approved when the shop asks again |
| Any other | declined, `wrong_details` |

| Error | When |
|---|---|
| 422 `market`: `unknown` | |
| 422 `provider`: `unknown`, `not_a_test` | |
| 422 `amount`: `invalid`, `wrong_currency` | Not above zero. Not the currency of the market |
| 422 `token`: `invalid`, `card_number` | Not 1 to 500 characters. It looks like a card number |

## Payments

`GET /v1/admin/payment/payments/7`

```json
{
  "id": "7", "purpose": null, "market": "1", "provider": "test", "test": true,
  "amount": {"amount": "12.00", "currency": "EUR"},
  "state": "approved", "reference": "test_5b0c...", "reason": null, "url": null,
  "created_at": "2026-12-28T10:00:00Z", "changed_at": "2026-12-28T10:00:01Z"
}
```

`GET /v1/admin/payment/payments` is a list with `limit` and `after`, the newest first.
