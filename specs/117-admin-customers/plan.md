# Plan: Customers in the admin

- **Two small additions to the API.** `GET /v1/admin/customer/accounts/{id}`, because the page of a customer has only the ID in its address. And the filter `customer` for
  `GET /v1/admin/sales/orders`. The column and its index are there since the orders of deleted customers, so nothing in the database changes.
- **Not by the email address:** it would show orders that somebody else has placed with it, and leave out those from before a change.
- **`admin/modules/customer`** has the list and the page, with the places `customer.accounts.columns`, `customer.account.panels` and `customer.account.actions`.
- **`admin/modules/sales`** adds the orders to `customer.account.panels`, and the page of an order links to the customer.
- **The export is a file that the browser writes** from the answer. It is not in the cache of the admin.
- **After a deletion, the dialog stays open** and says that it is done, as for a cancelled order. Only then the page goes to the list.

**Constitution**: no new dependency, no migration. Permissions are checked by the API, and the buttons follow them.
