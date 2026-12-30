# Delete or export a customer

A customer can get everything that the shop has about them, and can have the account deleted. This guide is for operators and for developers of storefronts and modules.

## What happens

| Deleted | Stays for ever |
|---|---|
| Name, email address and password of the account | Orders, with name, address, email and phone |
| Saved addresses | Invoices and credit notes, with name and address |
| Sessions, known devices, codes for a new password | Payments, parcels and started downloads |
| Carts, and what was chosen at the checkout | Logs, and the backups of logs and of the database |

**Nobody can undo it.** Write in your storefront what stays, before the customer sends the password.

**Laws such as the GDPR** often ask to keep invoices for some years, and to delete personal data when there is no reason to keep it any more. The platform does not
decide this for you. Ask a lawyer how long you may keep orders.

## In a storefront

```bash
curl -H "Authorization: Bearer $SESSION" http://127.0.0.1:4000/v1/customer/me/data
curl -X DELETE http://127.0.0.1:4000/v1/customer/me -H "Authorization: Bearer $SESSION" \
  -H "Content-Type: application/json" -d '{"password": "correct horse", "device": "ecomminux_customer_device_..."}'
```

- Send the [text of the device](sign-in-customers.md#know-the-device-again), if you have it. Otherwise a stranger who guesses passwords can block the deletion for 15 minutes.
- After the deletion, forget the session and the text of the device. If the same request comes twice, the second answer is 401.
- The customer cannot read old orders or start downloads any more. Offer the export first.

## For staff

A key with `customer.export` exports a customer, and one with `customer.delete` deletes one. **Check first who is asking**, because an email can come from anybody.

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/customer/accounts/12/data
curl -X DELETE http://127.0.0.1:4000/v1/admin/customer/accounts/12 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: delete-12" -H "Content-Type: application/json" -d '{}'
```

## Find the orders of deleted customers

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/sales/orders-of-deleted-customers
```

Each entry has the order, the old number of the customer, and when the order was placed and the account deleted. The oldest order is first. With the order, you find its invoices
and parcels. There is no command yet that removes personal data from them.

**Orders of guests are not in the list**, because a guest has no account. This is also true for an order that a customer placed before they registered.

## In a module

If your module keeps something for a customer, such as a wish list, add it to both:

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![when_customer_exports(add), when_customer_is_deleted(delete)]
}

fn add<'a>(database: &'a Database, of: &'a DataOf, export: &'a mut Export) -> Working<'a> {
    Box::pin(async move { export.add("wishes", &store::wishes(database.read(), of.customer).await?) })
}

fn delete<'a>(tx: &'a mut Tx, of: &'a DataOf) -> Working<'a> {
    Box::pin(store::delete_wishes(tx.db(), of.customer))
}
```

- The deletion runs in the transaction that deletes the account. If your function fails, nothing is deleted.
- No other request of this customer is running at this moment, so nothing can come later.
- Export nothing that is only for staff, and no secret.

All requests are in the [contract](../../specs/088-customer-data/contracts/http.md).
