# Offer shipping

A **shipping method** is a way to send an order, such as "Standard". This guide is for people who set up a shop, and for developers who want
the prices of a shipping company.

**In the [admin](run-the-admin.md)**, the page of a market has its shipping methods, and the page of a product has the weight of each variant. Trying an address
still needs the API, and so do the weights of many products at once.

You need a key with `shipping.view` and `shipping.edit`, and a market with countries.

**1. Set the weights** of your variants in grams, with the packaging:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/shipping/weights \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: weights-1" -H "Content-Type: application/json" \
  -d '{"weights": [{"variant": "11", "grams": 350}]}'
```

You can skip this if your prices do not depend on the weight.

**2. Add a method.** This one costs EUR 4.90 up to 1 kg and EUR 7.90 up to 10 kg, and is free from EUR 50.00 on:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/shipping/methods \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: method-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "code": "standard", "name": "Standard", "active": true,
    "free_from": {"amount": "50.00", "currency": "EUR"},
    "rates": [{"up_to": 1000, "price": {"amount": "4.90", "currency": "EUR"}},
      {"up_to": 10000, "price": {"amount": "7.90", "currency": "EUR"}}]}'
```

For one price at any weight, send `"rates": [{"price": {"amount": "5.00", "currency": "EUR"}}]`.

**3. Try it** with variants and an address:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/admin/shipping/markets/2/rates?lines=11:2&country=FR&postcode=75001"
```

`methods` has what a buyer can choose. `others` says why the rest is not offered:

| `reason` | What to do |
|---|---|
| `weight_missing` | Set the weight of every variant in the order |
| `too_heavy` | Add a price for more weight |
| `country`, `postcode` | Nothing, if the method is not for this place |
| `postcode_missing` | Ask the buyer for the postcode |

All fields and errors are in the [contract](../../specs/041-shipping-rates/contracts/http.md).

## Islands and regions

Use two methods. Postcodes in Corsica begin with 20:

- "Standard" with `"countries": ["FR"], "not_postcodes": ["20"]`
- "Corsica" with `"countries": ["FR"], "only_postcodes": ["20"]`

## Good to know

- Gift cards and other things that are not shipped do not count, also not for `free_from`. If nothing is shipped, `needed` is `false`.
- A missing weight never counts as zero. A sofa would otherwise travel for the price of a letter.
- An edit replaces everything. Read the method first, and send all fields again with its `version`.
- Methods are not deleted. Send an edit without `active`.
- Guests see it in the [totals](show-totals.md) of their cart.
- The size of a parcel does not count.

## Ask a shipping company

A module can [replace the service](replace-a-service.md) `shipping.rates`:

```rust
struct MyCompany;

impl ShippingRates for MyCompany {
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> Answering<'a> {
        Box::pin(async move {
            // Keep the methods of the shop, and add one.
            let mut rates = OwnRates.rates(database, parcel).await?;
            let price = ask_the_company(parcel).await?;
            rates.methods.push(Rate::new("my_company", "My company", price));
            Ok(rates)
        })
    }
}

// in `impl Module`
fn replacements(&self) -> Vec<Replacement> {
    vec![shipping::api::RATES.replace(Arc::new(MyCompany))]
}
```

- The company has 5 seconds. Use a shorter limit of your own, and give back the shop's methods if it does not answer. Otherwise nobody can order during that time.
- Never send more about the buyer than the company needs. The parcel has only the country and the postcode.
- The answer is checked, see the [contract](../../specs/041-shipping-rates/contracts/modules.md).
