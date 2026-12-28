# Data Model: Capture and refund

## `payment.payment`, new column

| Column | Rules |
|---|---|
| `holds_first` | Whether the money must still be taken after `approved`. False for payments from before |

## `payment.move`

| Column | Rules |
|---|---|
| `id` | |
| `key` | Random and unique. The provider gets it in every request for this move |
| `payment_id` | |
| `kind` | `capture` or `refund`. At most one capture that is not refused for each payment |
| `minor` | Above zero, in the currency of the payment |
| `state` | See below |
| `reference` | The name at the provider, or what staff have entered. Another one for each move of a payment |
| `note` | Why, for staff |
| `tries`, `busy_until` | As in `payment` |
| `created_at`, `changed_at` | |

## States

| State | Meaning | Next |
|---|---|---|
| `new` | The provider was not asked | `sent` |
| `sent` | Asked, without a result. The money may be gone | `waiting`, `done`, `refused` |
| `waiting` | The provider needs more time | `done`, `refused` |
| `done` | The money has moved | |
| `refused` | It is certain that no money has moved, and none will | |

## The rule

Taken = the whole payment if it is `received`, or `approved` without `holds_first`. Otherwise its capture that is `done`, or nothing.

Refunds that are not `refused` ≤ taken.
