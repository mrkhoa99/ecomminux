# Plan: Stock in the admin

- **One module, one folder:** `admin/modules/inventory`, with three pages and one part in `catalog.product.panels`.
- **The page of a variant is the centre.** It has the levels, the orders that hold pieces, the history and the people. The list and the product link to it.
- **Correct or count?** A correction is a dialog for one variant, because staff know what has happened. A count is a page for all variants of a product, because staff
  look at a whole shelf.
- **Nobody types a sign.** What has happened decides if pieces are added. "Something else" is there twice, for adding and for taking away.
- **A count sends only what was written differently**, each with its version. So a level that nobody has touched cannot stop the others. The problems of the shop are moved to the right
  line, as for parcels.
- **After a conflict, the new numbers replace the old ones.** Keeping what was written would hide that the shelf is another one now.
- **"Who" is a list beside the history.** Both have times, but no common number, so the page does not guess which lines belong together.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them.
