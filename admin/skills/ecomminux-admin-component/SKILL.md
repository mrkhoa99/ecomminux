---
name: ecomminux-admin-component
description: Builds a new component for pages of the ecomminux admin, with all its states, the keyboard, a screen reader and small screens. Use only when no shared component and no two of them together can do it.
---

# Make a component for the admin

All paths begin at the folder of the project.

1. **Is there one already?** Read "Which component?" in `docs/guides/admin-pages.md`, and look at `admin/src/components`. If one fits, use it and stop here.
2. **Read** "Make a component" in `docs/guides/new-admin-ui.md`. Each point there counts.
3. **Start from the example:** `admin/examples/gift_cards/board.tsx`, with `admin/examples/gift_cards/board.css` beside it.
4. **Write it** in `admin/modules/<module>/`. It gets its data and texts from the page, and does not ask the shop itself.
5. **Show each state** on the page with all components, as `admin/examples/gift_cards/boards.tsx` does. The entry in `admin/examples/gift_cards/index.ts` is a part for the place `admin.components.panels`.
6. **Test it** with the skill `ecomminux-admin-test`: use it only with the keyboard, and see where the focus is after each step.
7. **Look at it** with the skill `ecomminux-admin-look`, at the address `/components`.

A new library is not allowed. If the component cannot be made without one, say so and stop.
