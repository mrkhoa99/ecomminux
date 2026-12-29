# HTTP Contract: Coupon codes

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). The permissions are those of [promotions](../../035-promotion-rules/contracts/http.md).

## Promotions

`POST /v1/admin/promotion/promotions` also takes `"needs_code": true`. `PUT` does not know this field. All answers with promotions have it.

## Codes

`POST /v1/admin/promotion/promotions/{id}/coupons` adds 1 to 1,000 codes with the same limit. Either all are saved or none.

```json
{"codes": ["EARLY", "summer-10"], "uses": 100}
```

```json
{"coupons": [{"id": "1", "code": "EARLY", "version": "1"}, {"id": "2", "code": "SUMMER-10", "version": "1"}]}
```

`uses` is 1 to 1,000,000,000. Without it, there is no limit.

`PUT /v1/admin/promotion/coupons/{id}` replaces `uses` and `stopped`. It needs the `version`. Without `uses`, there is no limit any more.

```json
{"version": "1", "uses": 200, "stopped": false}
```

`GET /v1/admin/promotion/promotions/{id}/coupons` is a list with `limit` and `after`:

```json
{"id": "1", "version": "1", "code": "EARLY", "uses": 100, "used": 17, "stopped": false}
```

| Error | When |
|---|---|
| 422 `id`: `needs_no_code` | The promotion is for everybody |
| 422 `codes`: `required`, `too_many` | None, or more than 1,000 |
| 422 `codes[2]`: `invalid`, `repeated`, `taken` | At most 20 of them |
| 422 `uses`: `invalid` | |
| 404, 409 | Unknown promotion or coupon, or changed since it was read |

## Try a cart

`GET /v1/admin/promotion/markets/{market}/discounts?lines=11:2&codes=early,WELCOME` takes up to 10 codes. The answer has two new parts:

```json
{
  "discounts": [{"promotion": "1", "name": "Early", "coupon": "1", "amount": {"amount": "12.00", "currency": "EUR"}, "lines": []}],
  "codes": [
    {"code": "EARLY", "coupon": "1", "promotion": "1", "reason": null},
    {"code": "WELCOME", "coupon": null, "promotion": null, "reason": "unknown"}
  ]
}
```

- `reason` is empty if the code counts. The reasons are in the [data model](../data-model.md#why-a-code-does-not-count).
- `coupon` in a discount is empty if the promotion does not need a code.
- With `at`, the promotions are those of that moment, but the uses are those of now.

| Error | When |
|---|---|
| 422 `codes`: `invalid`, `too_many`, `repeated` | An empty code, more than 10, or one twice |

## For modules

```rust
pub async fn discounts(database, market, lines: &[(i64, u32)], codes: &[&str], at) -> Discounts;

/// Commands to run inside the command that saves or cancels an order.
pub struct UseCoupons { pub order: i64, pub coupons: Vec<i64> }
pub struct GiveBackCoupons { pub order: i64 }
```

`UseCoupons` fails with 422 `coupons[0]`: `stopped`, `used_up`, `not_running`, or with 404. Then the whole order fails.
