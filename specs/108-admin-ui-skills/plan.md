# Plan: Skills for a new admin UI

- **Four more skills** in `admin/skills`: planning a page, a component, an app of one's own, and looking at a page. `npm run skills` of W4 puts them into a project.
  They point to one new guide, `new-admin-ui.md`.
- **`@ecomminux/admin/app`** is a second package of the admin for other apps: the sign-in, permissions, requests and components, without the places for modules. So nobody
  copies the code of the sign-in, and it gets better with each upgrade. Our own admin uses the same code (`src/gate.tsx`).
- **`admin/examples/own_app`** is a small complete app. It must pass `sign-in.spec.ts`, the same tests as our admin. `own-app.ts` has its build in one line.
- **`npm run look`** (`look.ts`, `look-at.ts`) starts a shop for tests, opens the page in eight states, makes pictures, and measures what a program can measure. It uses Playwright
  and axe, which the tests have already. No new library.
- **The limits are code, not words:** the command takes only a database on this computer whose name ends with `_look` or `_test`, and gives the shop no other settings of the
  computer. The agent may run only this command, because `look-only.ts` is asked before each one.
- **A component of a module** has its styles in a `.css` file beside it. `admin/examples/gift_cards/board.tsx` is the example.

**Constitution**: principle V. The API decides about permissions, also for an app of one's own, and the limits of the agent are in code. Principle VII: the new package has the same promise as the first one.
