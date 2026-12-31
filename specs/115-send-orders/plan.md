# Plan: Send and cancel orders in the admin

- **Three modules, three folders:** `admin/modules/fulfilment` and `invoicing` are new, and `sales` gets a button in its own place `sales.order.actions`.
- **Sending is a page**, not a dialog, because it has several fields. It begins with everything that is left, so a whole order needs no typing. One form for each location.
- **Zero pieces are left out of the request.** So the lines of the request are not those of the page, and the problems of the shop are moved to the right line.
- **After a change, everything that is shown is read again.** A parcel changes stock, payment and invoices, and no module knows all of the others.
- **The invoice comes a moment after the order**, from a job. The page asks again a few times, and then stops.
- **Documents have no request for one of them**, so their page reads those of the order. For the printer, the menu and the buttons are left out.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them.
