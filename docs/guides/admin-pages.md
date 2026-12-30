# Pages of the admin

How to write a page for the [admin](run-the-admin.md), and when to use which component. Open `/components` in the admin to see all of them.

> For now, pages are added in the folder `admin/`. Modules get places for their own pages with the spec W2.

## Add a page

Add it to `admin/src/pages/index.ts`, with its permission:

```ts
{ address: "/staff", title: texts.staff.title, permission: "access.manage", content: lazy(() => import("./staff.tsx")) },
```

The menu shows it only to people with the permission. This only helps them: **the API decides**, and never the page.
`src/pages/staff.tsx` is a complete example with a list.

## Rules

- **Ask the shop only with `ask(shop.GET(...))`.** It throws `Refused` if the shop says no, and another error if there is no answer.
- **Send a change with `useChange`.** If the answer is lost and somebody sends the same again, the shop does it once.
- **Read with TanStack Query** (`useQuery`, `useInfiniteQuery`). It keeps answers for a short time and asks again.
- **Words belong in `src/texts/en.ts`.** To add a language, copy the file, and add it in `src/texts/index.ts`.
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
| Let people choose from up to about 10 things | `ChoiceField` |
| Start the most important action | `Button kind="main"`, at most one on a page or in a dialog |
| Remove or stop something | `Button kind="danger"`, and ask before |

A form shows each problem of the API at its field by itself, if the field has the same name as in the API. All others are shown above the form.
What somebody has written stays, also if the sign-in ends meanwhile.
