# Data Model: Payment providers

## `payment.market`

| Column | Meaning |
|---|---|
| `market_id`, `version` | of the catalog |
| `providers`, `names` | arrays of the same length, one place for each method, in the order for buyers |

## `payment.payment`

| Column | Meaning |
|---|---|
| `id` | |
| `key` | a UUID for the provider, once |
| `purpose` | what it is for, such as `sales.order/12`. Null for a trial. Once, except for declined payments |
| `market_id`, `provider`, `test` | |
| `minor`, `currency` | the amount |
| `token` | null after the final result |
| `state` | `new`, `sent`, `waiting`, `approved`, `declined` |
| `reference` | the name of the payment at the provider. Once for each provider |
| `reason` | only if it was declined |
| `url` | where the buyer confirms it. Only while it is waiting |
| `tries`, `busy_until` | how often the provider was asked, and until when somebody waits for its answer |
| `created_at`, `changed_at` | |

```text
new -> sent -> approved | declined
         \-> waiting -> approved | declined
```

## `payment.test_payment`

What the test provider remembers: `key`, `token`, `minor`, `currency`.

## Change log

| Kind | ID | Action |
|---|---|---|
| `payment.payment` | the payment | `created`, `waiting`, `approved`, `declined` |
| `payment.market` | the market | `created`, `edited` |

## Job

`payment.finish` with the ID of the payment.
