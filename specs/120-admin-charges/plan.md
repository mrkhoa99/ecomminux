# Plan: Tax, shipping, payment and the seller in the admin

- **Four parts in `catalog.market.panels`**, from `tax`, `shipping`, `payment` and `invoicing`. Each asks only its own API, and says what is missing.
- **Small settings in a dialog, lists on a page.** Tax settings and the seller are dialogs. Tax rates, shipping methods and payment methods have lines to add and remove, so they have pages.
- **Lines have the names of the API**, such as `rates[0].price`, so the problems of the shop find their fields without a translation.
- **Three helpers for all modules:** `askIfThere` (settings that nobody has set are a 404), `showCountry`, and `Changed` for the message after a conflict.
- **What a provider needs is decided by the shop.** The page shows all fields with a hint, because the API does not say it before.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them.
