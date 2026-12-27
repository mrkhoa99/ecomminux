# Research: Payment providers

## 1. A list of providers, not a replaceable service

**Decision**: providers join at the place `payment.providers`, as delivery kinds do in the catalog.

**Rationale**: a shop often has a card, a wallet and an invoice at once. A replaceable service has one implementation (F12).

## 2. Three steps

**Decision**: save the payment, ask the provider without a transaction, save the answer. Before each request, the payment is marked as sent.

| Stopped | What the shop knows | What happens next |
|---|---|---|
| Before the request | new, or sent | The provider does not know the key, so the request is sent |
| During it, or before the answer is saved | sent | The provider is asked for the key, and gives the real result |
| After it | final | Nothing |

**Rationale**: each step can be repeated. No point needs a guess.

## 3. The key

**Decision**: a random UUID for each payment. The provider gets it with every request, and must never pay twice for it.

**Rationale**: the ID of the row is not enough. Two shops, or a shop and its copy from a backup, can use one account at a provider and have the same IDs.

## 4. One request at a time

**Decision**: who asks the provider marks the payment as busy for 30 seconds, which is longer than the 20 seconds for an answer. Others get the
payment as it is.

**Rationale**: many providers refuse a second request while the first one runs. After a crash, the mark ends by itself. **Refused**: a lock in the
database, because it would need an open transaction. If somebody still answers after the mark has ended, nothing bad happens: the key is the same.

## 5. The job

**Decision**: each payment adds a job that begins after one minute, and tries again for about a day and a half. Normally the payment is final by then,
and the job does nothing. The kernel gets `Tx::add_job_after` for this.

**Rationale**: the worker would otherwise race with the request of the buyer. **Refused**: adding the job only after a failure, because after a crash
nobody could add it.

## 6. Errors are not "declined"

**Decision**: a provider has three answers: approved, declined, waiting. Everything else is an error, and leaves the payment open.

**Rationale**: "declined" frees the goods and lets the buyer pay again. After an error, the money may be gone already.

An approved amount is part of the answer. Some providers count in other units for some currencies (see 002-money), and such a mistake would be off
by a factor of 100.

## 7. Reasons

**Decision**: five words that a buyer may see: `declined`, `not_enough_money`, `wrong_details`, `expired`, `not_confirmed`.

**Rationale**: a suspicion of fraud is never shown, because it helps the thief. A provider uses `declined` for it.

## 8. Tokens

**Decision**: the token is in the row until the result is final, so that a lost request can be sent again. It is never in a job, an answer or a log.
A text of 12 to 19 digits with a correct check digit is refused.

**Rationale**: a mistake in a client could send real card numbers. A shop that stores them has to follow the strict rules for card data.

## 9. The test provider

**Decision**: a part of this module. It is always in the project, but no market offers it until staff say so, and each answer says `test`. It
remembers its payments in a table of its own, as a real provider would.

**Refused**: a switch in the settings of the program. Previews and tests need it too, and turning a method on already needs a permission.

A trial works only with a test provider. With a real one, it would take money without an order.

## 10. Results

Measured on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs. The shop has a million old payments.

| Goal | Result |
|---|---|
| SC-001: 1,000 random payments | Nobody paid twice, and all results are those of the bank. 837 requests or answers were lost, and the shop stopped 630 times. 531 of 586 buyers paid |
| SC-002: 20 callers | 20 rounds, one request each |
| SC-003: less than 25 ms | asking and saving: middle 3.0 ms, 99% 8.5 ms. Starting a payment: middle 1.6 ms, 99% 4.7 ms |
