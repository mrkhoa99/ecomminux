# HTTP Contract: Customer addresses

With the session of a customer. Changes need an `Idempotency-Key`.

| Request | Body | Answer |
|---|---|---|
| `GET /v1/customer/addresses` | | `{"addresses": [...]}`, the usual one first |
| `POST /v1/customer/addresses` | `{"address": {...}, "usual": false}` | `{"id": "1", "version": "1"}` |
| `PUT /v1/customer/addresses/{id}` | `{"version": "1", "address": {...}, "usual": true}` | `{"id": "1", "version": "2"}` |
| `DELETE /v1/customer/addresses/{id}` | `{}` | `null` |

Staff with `customer.view`: `GET /v1/admin/customer/accounts/{id}/addresses`, with the same answer.

One in the list:

```json
{"id": "1", "version": "1", "usual": true, "address": {"name": "Anna Example", "company": null, "street": "1 Long Road",
  "city": "Paris", "region": null, "postcode": "75001", "country": "FR", "phone": null}}
```

`usual` can be left out. `false` takes nothing away.

| Problem | Status |
|---|---|
| A field is wrong | 422, such as `address.city` `required` |
| There are 50 already | 422 `address` `too_many` |
| Another version | 409 |
| It does not exist, or belongs to somebody else | 404 |
| Nobody is signed in | 401 |
