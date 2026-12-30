---
name: ecomminux-admin-test
description: Writes and runs tests for pages and parts of the ecomminux admin, in a browser with a real shop. Use after each new or changed page, part or request of the admin.
---

# Test a page of the admin

All paths begin at the folder of the project.

1. **Read** "Test it" in `docs/guides/admin-pages.md`, and "Test it" in `docs/guides/run-the-admin.md` for what must run.
2. **Look at tests that work:** `admin/modules/catalog/tests/products.spec.ts` uses pages in a browser. `admin/modules/catalog/tests/products.unit.ts` tests rules without one.
3. **Write** `admin/modules/<module>/tests/<page>.spec.ts`. At least:
   - what people do on the page, and that the shop has it afterwards;
   - a person without the permission does not see it;
   - a request that the shop refuses shows its problem, and what was written stays;
   - `isUsable(page)`, once for each state that looks different.
4. **Find things as people do:** by their label, role and text, never by a class or an ID in the code.
5. **Make the test fail once.** Break the code on purpose, see the test fail, and put the code back. A test that cannot fail proves nothing.

Use only an empty database for tests, never one of a real shop. If something needed is not there, such as the database, say that the tests did not run.
