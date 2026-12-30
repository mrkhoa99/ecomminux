/** An example of a module in the admin: a page, and one part of each kind. See docs/guides/admin-pages.md. */
import type { Module, Panels } from "@ecomminux/admin";

declare module "@ecomminux/admin" {
  interface Places {
    "gift_cards.list.panels": Panels<{ count: number }>;
  }
}

export default {
  pages: [
    { address: "/gift_cards", title: { en: "Gift cards" }, permission: "access.manage", content: () => import("./list.tsx") },
  ],
  parts: [
    { place: "access.staff.columns", title: { en: "Cards sold" }, content: () => import("./sold.tsx") },
    { place: "admin.components.panels", order: 20, content: () => import("./panel.tsx") },
    { place: "admin.components.columns", title: { en: "As a gift card" }, content: () => import("./column.tsx") },
    { place: "admin.components.filters", content: () => import("./filter.tsx") },
    { place: "admin.components.fields", content: () => import("./fields.tsx") },
    { place: "admin.components.actions", permission: "access.manage", content: () => import("./action.tsx") },
  ],
  places: {
    "gift_cards.list.panels": { kind: "panels", about: "The list of gift cards. Gives how many there are" },
  },
} satisfies Module;
