# New pages and apps for staff

For pages that no list or form covers, and for an app of your own instead of our [admin](run-the-admin.md). First read
[Pages of the admin](admin-pages.md). Its rules count here too.

## Plan a page

**Ask first, then choose the form.** Who uses the page, and how often? What do they want to have done when they leave it? How many things are
there: 10, or 100,000? Do they use a phone, a scanner or a large screen?

| Form | When | Example |
|---|---|---|
| **List** | People look for one of many things, or compare them | `admin/modules/access/staff.tsx` |
| **Detail** | People look at one thing, or change it | `admin/modules/catalog/product/edit.tsx` |
| **Steps** | Something is done rarely and in a fixed order, and a mistake is expensive | `admin/src/pages/sign-in.tsx` |
| **Board** | Up to about 100 things go through a few states, and people move them | `admin/examples/gift_cards/board.tsx` |
| **Overview** | People want to know what needs their attention, and go on from there | `admin/src/pages/start.tsx` |

- **If two fit, take the one that is higher in the table.** It is easier to learn, and has more finished components.
- **One page has one form.** A list with a form for each line, or a board with 20 filters, is two pages.
- **People who do something 100 times a day** need few clicks and the keyboard. People who do it once a year need explanations.
- Look whether the API has what the page needs. A board needs a request that moves one thing.
- Write down before you begin: the people, the form, the requests with their permissions, and what the page shows when it is empty, loading and refused.

**A design from somewhere else** gives the order and the content of the page. Keep the shared components, and say what does not fit. A completely new look needs a
designer.

## Make a component

First look at `/components` in the admin, and at [Which component?](admin-pages.md#which-component). Two of them together are often enough.

`admin/examples/gift_cards/board.tsx` is a complete example. A component of your own:

- **It is in the folder of your module**, with its styles in a `.css` file beside it that it imports. This is the only place for styles.
- **Each class begins with the name of the module**, such as `.gift-cards-board`. The styles of all modules are on one page.
- **Colours, spaces and corners come from the variables** at the top of `admin/src/style.css`. They change by themselves on a dark screen.
- **It has every state:** full, empty, loading, error, busy, and without the permission.
- **It works with the keyboard.** Use `button`, `a` and fields, and never a `div` with a click. If something moves or goes away, put the focus
  where people go on. Dragging with the mouse is only allowed if there is a button for the same.
- **A screen reader says what it is and what has happened.** Each button has a name that is clear without what is around it, and a change is told with `Message`.
- **It fits on a screen of 360 pixels**, also with a long text without spaces.
- **It is on the page with all components**, in each state. Add it to the place `admin.components.panels`, as `admin/examples/gift_cards/boards.tsx` does.

## Look at a page

```bash
cd admin
docker compose exec postgres createdb -U postgres admin_look    # only once
npm run look -- /access/staff
```

This starts **a shop of its own for tests**, opens the page in Google Chrome, and writes pictures to `admin/test-results/look`: normal, on a phone, dark, with long texts, empty, loading and
with an error. It also presses the tab key through the page, and lists what it has measured. It needs the program of the shop, as in [Test it](run-the-admin.md#test-it).

| | |
|---|---|
| `--click "Make a gift card"` | Clicks this first, for example to open a dialog. Can be there more than once |
| `--data admin/modules/gift_cards/tests/data.ts` | Makes data first. The file has `export default async (shop: Shop) => {...}`, and can give the address of the record that it has made |
| `--app apps/warehouse` | Looks at an app of your own |
| `ADMIN_MODULES=examples/gift_cards` before the command | Adds a module that is not in the shop |

- **A real shop is never used.** The database must be on this computer, and its name must end with `_look` or `_test`. Anything else is refused.
- **No measured problem does not mean that the page is good.** Look at the pictures, or let the agent `ecomminux-admin-looker` do it.
- If it says "Could not look", nothing is known about the page.

### What to look for in the pictures

- **The most important thing is seen first**, and there is one main action.
- **Things that belong together are close together**, and lines and columns begin at the same edge.
- **Nothing is cut off or covers something else**, also on a phone and with long texts.
- **Everything can be read on a dark screen**, also pictures and lines.
- **Each state says what is going on and what to do next.** An empty page is not a mistake, and an error has a way on.
- **The tab key goes in the order in which people read.**

## An app of your own

For staff with a job that our admin does not fit at all, such as a warehouse with scanners. It is more work than a module: **you keep the frame, the menu and the
pages up to date yourself, and modules cannot add pages or parts to it.** If one page is enough, write a module.

### What you can use

| Package | In another app? |
|---|---|
| `@ecomminux/client` | **Yes, everywhere**, also without React. It has the types and the retry keys |
| `@ecomminux/admin/app` | **Yes, with React, TanStack Query and TanStack Router.** It has the sign-in with all steps, permissions, `ask`, `useChange`, and the components |
| `@ecomminux/admin/style.css` | **Yes**, together with the components. Change the variables at its top in a file of your own, which you import after it |
| `@ecomminux/admin` | **No.** It is for modules of our admin, because it has their places |

What is in `@ecomminux/admin/app` stays until the next major version. Other files of the admin can change with every version.

### Start

`admin/examples/own_app` is a complete app with the sign-in, permissions and one list. Copy it, and change `../../` to `../../admin/` in `vite.config.ts` and `tsconfig.json`:

```bash
mkdir -p apps && cp -R admin/examples/own_app apps/warehouse && cd apps/warehouse
sed -i.old 's#"../../#"../../admin/#' vite.config.ts tsconfig.json && rm *.old
npm install && npm run dev
```

The admin must be ready as in [Work on it](run-the-admin.md#work-on-it), because the app uses its files. Then open `http://127.0.0.1:4120`.

### Keep these

- **`SignedInOnly` is around all pages for staff.** It has the sign-in with each step that the shop asks for. If the sign-in ends, the page stays, and nothing that was written is lost.
- **`/password` and `/forgotten` are pages of the app**, because the links in the emails of the shop lead there. `email.staff_link` has only one address, so
  decide whether your app or the admin has it.
- **`Allowed` is around each page with a permission.** It only helps people. The API decides.
- **`QueryClientProvider` gets `queries`** of the package. It forgets everything when somebody else signs in.
- **Requests, changes and errors** as in the [rules](admin-pages.md#rules): `ask`, `useChange`, and `Trouble`. For lists in pages, look at `products.tsx`.
- **The app has an address of its own, with the API at the same address.** Use the server of [Run the admin](run-the-admin.md#give-it-to-your-staff), with
  its content security policy and the files of `dist/`.
- **The app has the same versions of React and TanStack** as `admin/package.json`. Compare them after each upgrade.

**Test the sign-in** as `admin/tests/sign-in.spec.ts` does. These tests also run with the example.

### Without React

Use `@ecomminux/client`, and write the sign-in yourself. `admin/src/session.ts`, `admin/src/shop.ts` and `admin/src/pages/sign-in.tsx` show what it needs:

- After the password, the shop answers with a session, or with `step` and `continue`. There can be several steps, also with names that you do not know.
- Send `device` with the password, and keep the new one from the answer. Otherwise strangers with wrong passwords can lock somebody out.
- The answer 401 means that the session has ended. Ask for the password again, and keep what was written.
- Send a change again with **the same** `Idempotency-Key` if there was no answer, and with a new one after an answer.
- Answers have `problems` with the name of the field, and `Retry-After` if somebody asks too often.
- Lists have `next`. Send it as `after`, until it is `null`.
- Send the `version` that was read with a change, and never a newer one without its data.
