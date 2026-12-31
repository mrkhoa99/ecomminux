# Plan: Markets, channels and locations in the admin

- **Beside their API:** pages in `admin/modules/catalog/market` and `admin/modules/inventory`, a small part in `pricing`.
- **One new place, `catalog.market.panels`.** Locations and missing prices use it now. Tax, shipping, payment and the seller follow with the next spec.
- **One form** for a new market and one that exists. It sends only what is different, with the version that was read first.
- **Countries are one field with codes.** 250 boxes to tick would be slower. `Intl.DisplayNames` shows what the codes mean, without a new list.
- **Locations of a market are one field for each choice**, with an empty one at the end. That works with the keyboard, and the shop names the wrong line.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them.
