# Pages of the admin

How to write a page for the [admin](run-the-admin.md), and when to use which component. For unusual pages, new components and apps of your own, read
[New pages and apps for staff](new-admin-ui.md) too. Open `/components` in the admin to see all of them.

**`admin/examples/gift_cards` is a complete example** with a page and one part of each kind. Try it with
`ADMIN_MODULES=examples/gift_cards npm run dev` in the folder `admin/`, and open `/components`.

## Add a page

`modules/` has only Rust, and the pages of the modules are in `admin/modules/`. For the module `gift_cards`, write `admin/modules/gift_cards/index.ts`:

```ts
import type { Module } from "@ecomminux/admin";

export default {
  pages: [
    { address: "/gift_cards", title: { en: "Gift cards" }, permission: "gift_cards.view", content: () => import("./list.tsx") },
  ],
} satisfies Module;
```

- No other file changes. The build finds it if the module is in `shop/Cargo.toml`. **Both folders need the same name.**
- **This file imports only types and its own files**, because the build reads it without a browser. Pages are loaded with `import()`.
- The address begins with the name of the module. `/gift_cards/$id` is a page for one record.
- `menu` is the position in the menu: small numbers come first, 100 without it, and `false` is not in the menu.
- The menu shows the page only to people with the permission. This only helps them: **the API decides**, and never the page.
- A page imports components, the client and the types of the API from `@ecomminux/admin`. React and TanStack are those of the admin. A module cannot
  add libraries.

`admin/modules/access` is a small real one, with a list.

**With an AI tool?** `npm run skills` in the folder `admin/` teaches it this guide, see [below](#work-with-an-ai-tool).

## Add something to a page of another module

Pages have **places**. `npm run places` lists all of them, and what is in them. Add a part to `index.ts`:

```ts
parts: [
  { place: "access.staff.columns", title: { en: "Cards sold" }, content: () => import("./sold.tsx") },
],
```

| Kind | What it adds | It gets |
|---|---|---|
| `panels` | Something on the page | `record` |
| `columns` | A column of a list | `record`, of the line |
| `actions` | Buttons | `record` |
| `fields` | Fields in the form. Use `usePartForm` and `PartForm` | `record` |
| `filters` | Controls for a list | `filter` and `change` |

- With a `permission`, the part is not shown and not loaded for others. `order` decides about the position, then the name of the module.
- A part with a mistake shows a message, and the page around it works.
- The fields of a part are saved **after** the page itself, with a request of their own. If only this fails, people are told, and can send it again. So
  the request must be one that can be repeated.

## Give others a place

Add it to `places` in `index.ts`, with its type, and show it on the page:

```ts
declare module "@ecomminux/admin" {
  interface Places {
    "gift_cards.list.panels": Panels<{ count: number }>;
  }
}
```

```tsx
<Place name="gift_cards.list.panels" record={{ count }} />
```

For columns, use `useColumns`. **A place is a promise:** keep its name and its type until the next major version. To replace it, add the new place, and
write `ended: "gift_cards.new.place"` at the old one. Show both until then. The build warns everybody who uses the old one.

**If no place fits,** make a page of your own, or ask the owner of the page for a new place. A copy of the page, or a change of it, is lost
with the next upgrade.

## Rules

- **Change nothing in `admin/` outside of your folder in `admin/modules/`.** An upgrade writes over it. Your pages, parts and tests are in your own folder.
- **Ask the shop only with `ask(shop.GET(...))`.** It throws `Refused` if the shop says no, and another error if there is no answer.
- **Send a change with `useChange`.** If the answer is lost and somebody sends the same again, the shop does it once.
- **A button needs the permission of its request.** `useMe().data?.permissions` has those of the person. Do not show a button that would always be refused.
- **Read with TanStack Query** (`useQuery`, `useInfiniteQuery`). It keeps answers for a short time and asks again.
- **Words of a module:** `choose({ en: {...}, de: {...} })`, as in `admin/modules/access/texts.ts`. Those of the admin itself are in `src/texts/en.ts`.
- **Times, money and countries:** only `showTime`, `showMoney` and `showCountry`.
- **Settings that nobody may have set yet** are a 404. Read them with `askIfThere`, which gives `null` then.
- **After a conflict in a form,** `Changed` says that somebody else was faster, and loads what is there now.
- **No styles in a page.** If something is missing, [make a component](new-admin-ui.md#make-a-component), with all its states on the page `/components`.
- **Everything has a name and works with the keyboard.** The components do this by themselves. So use them, and never a `div` with a click. A picture without
  a text beside it needs a text of its own.
- **Each page has a test.** See [Test it](#test-it).
- **One `<Title>` on each page.** It also tells a screen reader that the page is new.

## Which component?

| You want to | Use |
|---|---|
| Show many things of the same kind | `Table`. It has the states loading, empty and error |
| Show names with their values, such as the amounts of an order | `Facts` |
| Change something with more than one field | A page with `useShopForm` and `ShopForm` |
| Ask one question, such as "Remove this product?" | `Dialog`, with a way back. Never a long form |
| Say that something is done or did not work | `Message`, where people are looking |
| Show an error of the shop or the network | `Trouble`, with `again` if trying again can help, and `withReasons` outside of a form |
| Let people choose one of up to about 10 things | `ChoiceField` |
| Let people choose several of them | `ChoicesField` |
| Ask for more than one line of text | `LongTextField` |
| Show or edit up to 1,000 lines at once | `LongTable`. It draws only the lines that can be seen |
| Show an image of the shop | `Picture` |
| Let people choose files | `FileButton` |
| Keep people from losing what they wrote | `AskBeforeLeaving` |
| Start the most important action | `Button kind="main"`, at most one on a page or in a dialog |
| Remove or stop something | `Button kind="danger"`, and ask before |

A form shows each problem of the API at its field by itself, if the field has the same name as in the API. All others are shown above the form.
What somebody has written stays, also if the sign-in ends meanwhile.

## Edit something that others edit too

`admin/modules/catalog/product/` shows how, with the page of a product:

- **Send only what has changed**, with the `version` that was read. `draft.ts` makes this request, without React, so it is easy to test.
- **Never take a newer version without its data.** Otherwise the next save writes over what somebody else has changed, and nobody notices.
- With the code `conflict`, say that somebody else was faster, keep what is written, and offer to load the new version.

## Test it

Write `admin/modules/gift_cards/tests/list.spec.ts`. `npm test` in `admin/` finds it, starts a real shop, and uses the page in Chrome. What it needs is in
[Run the admin](run-the-admin.md#test-it).

```ts
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";

test("staff see the gift cards", async ({ page }) => {
  await signIn(page, await owner(), "/gift_cards");
  await expect(page.getByRole("heading", { name: "Gift cards" })).toBeVisible();
  await isUsable(page);
});

test("the page needs its permission", async ({ page }) => {
  await signIn(page, await withPermissions("sales.view"), "/gift_cards");
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
});
```

- `isUsable` looks for mistakes for people with a screen reader. Each test also fails if the browser writes an error.
- Every person has a `shop`, to make data for the test and to look at the result.
- Rules without a page go into `*.unit.ts`, which need no browser. `admin/modules/catalog/tests` has both.
- One file only: `npx playwright test list`. After a change, run `npm run build` first.

## Work with an AI tool

```bash
cd admin
npm run skills               # puts them into the project, and renews them after an upgrade
npm run skills -- --check    # only says what is old or missing
```

| Skill | For |
|---|---|
| `ecomminux-admin-page` | A page of a module |
| `ecomminux-admin-part` | Something on a page of another module |
| `ecomminux-admin-request` | Reading and changing data, with permissions and errors |
| `ecomminux-admin-test` | Tests |
| `ecomminux-admin-review` | Looking at a change, without changing anything |
| `ecomminux-admin-plan` | [Planning](new-admin-ui.md#plan-a-page) a page that no list or form covers |
| `ecomminux-admin-component` | [A new component](new-admin-ui.md#make-a-component) with all its states |
| `ecomminux-admin-app` | [An app of your own](new-admin-ui.md#an-app-of-your-own) for staff |
| `ecomminux-admin-look` | [Looking at a page](new-admin-ui.md#look-at-a-page) in a browser |

- They follow the open form [Agent Skills](https://agentskills.io), and are in `.agents/skills` for several tools and in `.claude/skills` for Claude Code. Commit them, so that
  everybody in your team has the same.
- **Claude Code also gets the agent `ecomminux-admin-reviewer`.** It can only read files. Ask for example: "Let the admin reviewer look at my change." Other
  tools use the skill for the review.
- **The agent `ecomminux-admin-looker` looks at a page in a browser**, always with a shop for tests. It can run only this one command.
- **TanStack Router and Table have instructions for AI tools in their packages**, in `admin/node_modules/@tanstack/*/skills`. They fit the installed version, so
  prefer them to what a tool remembers, above all for Table 9. Do not copy them.
- **Your changes stay.** The command never writes over a file that you have changed, and says so. For your own rules, better write a skill of your own.
- A review by an AI tool finds some mistakes and not all. The tests and a person still decide.
- The skills send nothing. But your AI tool sends what it reads to its company. Keep secrets out of the project.

Everything here also works without such a tool.
