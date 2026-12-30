---
name: ecomminux-admin-request
description: Reads or changes data of the shop from a page or part of the ecomminux admin, with permissions, errors, retries and versions. Use whenever code of the admin calls the API or shows a button that changes something.
---

# Ask the shop from the admin

All paths begin at the folder of the project.

1. **Find the request** in `clients/typescript/api.json`: its address, fields, permission and error codes. TypeScript checks them. Do not write types of answers by hand, and do not use `any` or `as` to silence it.
2. **Read** "Rules" in `docs/guides/admin-pages.md`, and "Edit something that others edit too" if the record has a `version`.
3. **Start from code that works:**

| You want to | Look at |
|---|---|
| Read a list in pages | `admin/modules/access/staff.tsx` |
| Change something with one button | `admin/modules/catalog/product/selling.tsx` |
| Save a form | `admin/modules/catalog/product/new.tsx` |
| Change a record that others change too | `admin/modules/catalog/product/edit.tsx` |
| Add fields to the form of another module | `admin/examples/gift_cards/product/fields.tsx` |

4. **Think of every answer:** it takes long, it is empty, the shop refuses it, somebody else was faster, there is no answer. The components in the guide have a state for each.
5. **After a change, read again what it touched,** with `invalidateQueries` of TanStack Query.

Never put a key, a password or the address of a shop into the code. The admin has the sign-in of the person already.
