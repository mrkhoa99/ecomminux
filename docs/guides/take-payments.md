# Take payments

This guide is for people who set up a shop. It shows how to choose payment methods and how to try them.

For cash on delivery and bank transfers, read [Pay later](pay-later.md). There is only a test provider for cards now, which takes no money. A real one comes as a module, see
[Add a payment provider](add-a-payment-provider.md). Buyers pay when they [place an order](place-an-order.md).

**In the [admin](run-the-admin.md)**, the page of a market has its payment methods, also for [paying later](pay-later.md). Trying a payment needs the API.

You need a key with `payment.view` and `payment.edit`, and a market.

**1. See which providers the shop has:**

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/payment/providers
```

**2. Choose what a market offers**, in the order for buyers:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/payment/markets/2 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: methods-1" -H "Content-Type: application/json" \
  -d '{"methods": [{"provider": "test", "name": "Test card"}]}'
```

Buyers see them at `/v1/payment/channels/eu_web`, without a key. A new shop offers nothing.

**Never offer the test provider in a real shop.** Everybody could then buy without paying. Its methods and payments have `"test": true`.

**3. Try a payment:**

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/payment/trials \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: trial-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "provider": "test", "token": "approve", "amount": {"amount": "12.00", "currency": "EUR"}}'
```

**4. Look at the result** a second later, with the `id` of the answer:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/payment/payments/1
```

Try other tokens too:

| Token | What happens |
|---|---|
| `decline`, `not_enough_money`, `wrong_details`, `expired` | It is declined |
| `timeout` | The provider takes the money, but does not answer. The payment is `sent`, and `approved` after about half a minute |
| `confirm` | It is `waiting` for the buyer, and `approved` about ten seconds later |

**5. Try a notice.** Many companies tell the shop when something has happened to a payment. Start a trial with the token `confirm`, wait for the state
`waiting`, and send this with the `reference` of the payment:

```bash
curl -X POST http://127.0.0.1:4000/v1/payment/notices/test -d '{"reference": "test_..."}'
```

The answer is always `{}`. The payment is `approved` a moment later, because the shop has asked the provider. The notice itself is never believed.

**6. Give it back**, or try the provider `test_hold`, which only holds the money first: see [Refund a payment](refund-a-payment.md).

## What the states mean

| State | Meaning |
|---|---|
| `new` | The provider was not asked yet |
| `sent` | The provider was asked, and the result is not known. **The money may be gone.** Do not ask the buyer to pay again |
| `waiting` | The buyer must confirm it, for example at `url`, or the provider needs more time |
| `approved` | The provider holds the money for the shop |
| `declined` | No money was taken. `reason` says why, in a word that a buyer may see |
| `to_collect` | The buyer pays at the door |
| `received` | Staff have the money |

`approved`, `declined` and `received` never change again.

## If notices do not arrive

The shop also asks by itself, so orders still end correctly, only later. The log has a line `a payment notice is not genuine` if the signature is wrong. Then compare
the secret of the shop with the one on the website of the company.

## If a payment stays open

The shop asks the provider again by itself, for about a day and a half. After that:

1. Read the log. It says why there is no result, such as `another amount` for a mistake in the module of the provider.
2. Look at the payment on the website of the provider.
3. After a repair, let the shop ask again: `ecomminux jobs retry --kind payment.finish`.
