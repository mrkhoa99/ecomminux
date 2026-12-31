# Plan: Prices in the admin

- **One module, one folder:** `admin/modules/pricing`, with two pages and one part in `catalog.product.panels`.
- **One page for one market**, because the API saves one market at once, and each has its own currency. The market is in the address.
- **As for counting stock:** only what is different is sent, with its version, and the problems of the shop are moved to the right line. After a conflict, the new prices replace the old ones.
- **An amount stays text** from the field to the request. The shop decides what is a price. Only its message for an unreadable one is replaced, because it has no example.
- **Removing is not asked in a dialog**, because it can be undone. The page says it beside the button, as long as a field is empty that had a price.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them.
