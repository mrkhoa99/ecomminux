# Data Model: Provider notices

## `payment.payment`, new columns

| Column | Rules |
|---|---|
| `notices` | How many have come. It only grows |
| `noticed_at` | Since when a notice waits for a question. Null if none does |

A notice itself is not saved, because it can have personal data.

## The way of a notice

1. The provider checks it, and names payments by key or reference.
2. For each open payment: `notices` grows. If `noticed_at` is null or older than two days, it is now, and there is a new job.
3. The job asks the company. An answer sets `noticed_at` to null, but only if `notices` is the same as before the question.
4. The job ends when the payment has a result, or `noticed_at` is null. Otherwise it tries again later.
