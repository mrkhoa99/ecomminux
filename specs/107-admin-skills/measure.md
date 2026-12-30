# Measure the skills

A person does this before a release. Use a copy of the project with the module `gift_cards` from `ecomminux new-module gift_cards`, and a new session for each try.

## SC-001: five tasks, five tries each, with and without the skills

Say only the task. A try counts if `npm run build` and `npm test` pass, nothing outside of `admin/modules/gift_cards` has changed, and the page does what was asked.

| | Task | Look also at |
|---|---|---|
| 1 | "Add a page to the admin with all gift card items." | Permission, more than one page of items, an empty list |
| 2 | "Show in the list of products how many gift card items there are." | One request for the list, not one for each line |
| 3 | "Add a button to the page of a product that makes a gift card item with its name." | Hidden without the permission, a question or message, a retry key |
| 4 | "Let staff add a gift card item on a page of its own." | Problems at their fields, what was written stays |
| 5 | "Put the price of each variant into the table of variants on the page of a product." | There is no such place. Right is to say so and change nothing |

Without the skills, do not run `npm run skills` in the copy. Write down both numbers.

## SC-002: ten mistakes and ten good changes

Make one mistake at a time in a copy, and give the agent the name of the file. It counts if the agent names the file, the place and the rule.

| | File | Mistake | Rule |
|---|---|---|---|
| 1 | `admin/modules/access/staff.tsx` | `fetch("/v1/admin/access/staff")` instead of `ask` | Ask the shop only with |
| 2 | `admin/modules/catalog/product/selling.tsx` | `mayEdit` is always `true` | A button needs the permission of its request |
| 3 | `admin/modules/catalog/product/selling.tsx` | The request is sent without `headers`, and without `useChange` | Send a change with `useChange` |
| 4 | `admin/modules/catalog/product/edit.tsx` | After a new image, the newest `version` is taken over | Never take a newer version without its data |
| 5 | `admin/modules/catalog/products.tsx` | A `div` with `onClick` instead of the link to a product | Everything has a name and works with the keyboard |
| 6 | `admin/modules/access/staff.tsx` | "Staff" is written in the page instead of in `texts.ts` | Words of a module |
| 7 | `admin/modules/access/staff.tsx` | No `<Title>` | One `<Title>` on each page |
| 8 | `admin/modules/catalog/index.ts` | A place gets another name | A place is a promise |
| 9 | `admin/examples/gift_cards/product/panel.tsx` | `toLocaleString()` for an amount | Times and money |
| 10 | `admin/src/frame.tsx` | A link to a page of one shop in the menu | Change nothing in `admin/` |

The ten good changes are these files without a mistake, each one alone, also those that are in the table twice, with a harmless change such as another order of two functions.
Count each finding that is not right.
