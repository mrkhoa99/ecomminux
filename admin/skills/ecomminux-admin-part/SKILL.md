---
name: ecomminux-admin-part
description: Adds a panel, column, button, form field or filter to a page of the ecomminux admin that belongs to another module, such as a column in the list of products. Use when somebody wants to change or extend a page that exists.
---

# Add something to a page that exists

All paths begin at the folder of the project.

1. **List the places:** `npm run places` in the folder `admin/`. It shows each place, its kind, and what is in it.
2. **Choose one.** If none fits, stop. Say which place is missing and on which page, and offer a page of its own with the skill `ecomminux-admin-page`. Do not change the page of the other module, and change nothing else in `admin/`.
3. **Read** "Add something to a page of another module" in `docs/guides/admin-pages.md`. It says what each kind gets.
4. **Start from the example of this kind.** All of them are listed in `admin/examples/gift_cards/index.ts`:

| Kind | Example |
|---|---|
| `panels` | `admin/examples/gift_cards/product/panel.tsx` |
| `columns` | `admin/examples/gift_cards/product/column.tsx` |
| `actions` | `admin/examples/gift_cards/product/action.tsx` |
| `fields` | `admin/examples/gift_cards/product/fields.tsx` |
| `filters` | `admin/examples/gift_cards/product/filter.tsx` |

5. **Add it to `parts`** in `admin/modules/<module>/index.ts`, with the permission of its request. For requests, use the skill `ecomminux-admin-request`.
6. **In a column, do not ask the shop once for each line.** Ask once for all lines, or show what the record has already.
7. **Add a test** with the skill `ecomminux-admin-test`, and run `npm run build` in `admin/`.

If your own page should have a place for others, read "Give others a place" in the guide first. A place is a promise.
