/** An example of a module in the admin: a page, a component of its own, and one part of each kind. See docs/guides/admin-pages.md. */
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
    { place: "admin.components.panels", order: 25, content: () => import("./boards.tsx") },
    { place: "admin.components.columns", title: { en: "As a gift card" }, content: () => import("./column.tsx") },
    { place: "admin.components.filters", content: () => import("./filter.tsx") },
    { place: "admin.components.fields", content: () => import("./fields.tsx") },
    { place: "admin.components.actions", permission: "access.manage", content: () => import("./action.tsx") },
    { place: "catalog.products.columns", title: { en: "As a gift card" }, content: () => import("./product/column.tsx") },
    { place: "catalog.products.filters", content: () => import("./product/filter.tsx") },
    { place: "catalog.product.panels", content: () => import("./product/panel.tsx") },
    { place: "catalog.product.fields", content: () => import("./product/fields.tsx") },
    { place: "catalog.product.actions", content: () => import("./product/action.tsx") },
  ],
  places: {
    "gift_cards.list.panels": { kind: "panels", about: "The list of gift cards. Gives how many there are" },
  },
} satisfies Module;
