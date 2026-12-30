---
name: ecomminux-admin-plan
description: Plans a new page for the staff of an ecomminux shop before it is written, by asking who uses it and choosing a list, detail, steps, board or overview. Use when the wish is open or unusual, such as a plan of the warehouse, or when somebody brings a design.
---

# Plan a page for staff

All paths begin at the folder of the project.

1. **Read** "Plan a page" in `docs/guides/new-admin-ui.md`.
2. **Ask the person** what the guide asks and what you cannot find out: who uses the page, how often, how many things there are, and on which screen. Ask at most four short questions at once. If nobody can answer, write down what you assume.
3. **Choose one form,** and say why in one sentence. Look at its example in the guide.
4. **Find the requests** in `clients/typescript/api.json`, with their permissions. If one is missing, stop and say which one. The module needs it first, see `docs/guides/add-an-endpoint.md`.
5. **Look for places first:** `npm run places` in `admin/`. If a part on a page that exists is enough, use the skill `ecomminux-admin-part`.
6. **Show the plan** in a few lines: people, form, content from top to bottom, main action, requests with permissions, and the states empty, loading and error. If there is a design, say what of it does not fit the shared components. Wait for a yes if the wish left something important open.
7. **Then build it** with the skill `ecomminux-admin-page`. For something that no component can do, use `ecomminux-admin-component`.
8. **Look at the result** with the skill `ecomminux-admin-look`.
