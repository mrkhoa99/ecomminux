---
name: ecomminux-admin-page
description: Adds a page of a module to the ecomminux admin, such as a list of gift cards or the page of one record. Use when somebody asks for a new page, a menu entry or a list for staff.
---

# Add a page to the admin

All paths begin at the folder of the project.

1. **Read** `docs/guides/admin-pages.md`: "Add a page", "Rules" and "Which component?". The rules there count, also where this skill does not repeat them.
2. **Look at an example that works:** `admin/examples/gift_cards` is the smallest one. `admin/modules/access` has a list that asks the shop, and `admin/modules/catalog` has a list with filters and a form.
3. **Is it a new page?** Something more on a page that exists is a part: use the skill `ecomminux-admin-part`.
4. **Find the requests** in `clients/typescript/api.json`. If the API does not have what the page needs, stop and say so. The module needs an endpoint first, see `docs/guides/add-an-endpoint.md`. Never make up an address.
5. **Write** `admin/modules/<module>/index.ts` and the page beside it. Use the permission that the API asks for. For requests, use the skill `ecomminux-admin-request`.
6. **Add a test** with the skill `ecomminux-admin-test`.
7. **Check it:** `npm run build` in the folder `admin/`. It names each mistake.

**Change nothing in `admin/` outside of your folder in `admin/modules/`.** If the page cannot be made without that, say what is missing and stop.
