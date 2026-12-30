# Pages of the admin

How to write a page for the [admin](run-the-admin.md), and when to use which component. Open `/components` in the admin to see all of them.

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

## Rules

- **Ask the shop only with `ask(shop.GET(...))`.** It throws `Refused` if the shop says no, and another error if there is no answer.
- **Send a change with `useChange`.** If the answer is lost and somebody sends the same again, the shop does it once.
- **Read with TanStack Query** (`useQuery`, `useInfiniteQuery`). It keeps answers for a short time and asks again.
- **Words of a module:** `choose({ en: {...}, de: {...} })`, as in `admin/modules/access/texts.ts`. Those of the admin itself are in `src/texts/en.ts`.
- **Times and money:** only `showTime` and `showMoney`.
- **No styles in a page.** If something is missing, add a component, with all its states on the page `/components`.
- **One `<Title>` on each page.** It also tells a screen reader that the page is new.

## Which component?

| You want to | Use |
|---|---|
| Show many things of the same kind | `Table`. It has the states loading, empty and error |
| Change something with more than one field | A page with `useShopForm` and `ShopForm` |
| Ask one question, such as "Remove this product?" | `Dialog`, with a way back. Never a long form |
| Say that something is done or did not work | `Message`, where people are looking |
| Show an error of the shop or the network | `Trouble`, with `again` if trying again can help |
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
