# Charge tax

This guide is for people who set up a shop, and for developers who want the tax of a company that calculates it.

The platform does not know any tax rates. You enter them, and you are responsible for them. Ask a tax adviser if you are not sure.

**In the [admin](run-the-admin.md)**, "Tax" has the rates of each country. The page of a market says if its prices include the tax, and the page of a product has its
class. Trying it still needs the API, and so do the classes of many products at once.

You need a key with `tax.view` and `tax.edit`, and a market.

**1. Set the rates of each country** you sell to. All rates of a country are saved together:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/tax/countries/FR \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: rates-1" -H "Content-Type: application/json" \
  -d '{"rates": [{"class": "standard", "percent": "20"}, {"class": "books", "percent": "5.5"}]}'
```

`standard` is needed. The other classes are words of your choice. Use the same ones in every country.

**2. Say whether the prices of the market include tax**, and how shipping is taxed:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/tax/markets/2 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: market-1" -H "Content-Type: application/json" \
  -d '{"prices_include_tax": true, "shipping_class": "standard"}'
```

Without `shipping_class`, shipping has the rates of the goods, in proportion to their value.

**3. Give products a class** if they are not standard:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/tax/products \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: books-1" -H "Content-Type: application/json" \
  -d '{"class": "books", "products": ["7", "8"]}'
```

**4. Try it** with variants, a country and the price of shipping:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/admin/tax/markets/2/tax?lines=11:2&country=FR&shipping=4.90"
```

`net` is without tax, and `gross` with it. The buyer pays `gross`. All fields and errors are in the
[contract](../../specs/042-tax-calculation/contracts/http.md).

## When a rate changes

Add the new rate with its start before the day comes, and keep the old one:

```json
{"version": "1", "rates": [
  {"class": "standard", "percent": "19"},
  {"class": "standard", "percent": "16", "starts_at": "2027-06-30T22:00:00Z"}
]}
```

Times are in UTC, so midnight in Berlin is 22:00 of the day before in summer. Add `at=2027-06-30T22:00:00Z` to the last request above to
try it.

## Good to know

- Missing rates are an error, and never count as no tax. If a country has no tax, enter `"percent": "0"` for `standard`.
- A class without a rate in a country has the standard rate there.
- The tax is rounded once for each rate, not for each line. So a line can have one cent more or less than you expect, but the sum is right.
- If prices include tax, every buyer in the market pays the same price, and the tax in it depends on the country.
- Guests see it in the [totals](show-totals.md) of their cart.
- There is one rate for a whole country. For states and cities, such as in the USA, you need a tax company.

## Ask a tax company

A module can [replace the service](replace-a-service.md) `tax.calculation`:

```rust
struct MyTaxCompany;

impl TaxCalculation for MyTaxCompany {
    fn tax<'a>(&'a self, database: &'a Database, asked: &'a Taxable) -> Answering<'a> {
        Box::pin(async move {
            // The rates of the shop are enough outside of the USA.
            if asked.address.country != "US" {
                return OwnTax.tax(database, asked).await;
            }
            ask_the_company(asked).await
        })
    }
}

// in `impl Module`
fn replacements(&self) -> Vec<Replacement> {
    vec![tax::api::CALCULATION.replace(Arc::new(MyTaxCompany))]
}
```

- The company has 5 seconds. If it does not answer, nobody can order during that time.
- Never send more about the buyer than the company needs.
- Give only the tax of each line and of shipping. The platform calculates the sums, and checks the answer. See the
  [contract](../../specs/042-tax-calculation/contracts/modules.md).
