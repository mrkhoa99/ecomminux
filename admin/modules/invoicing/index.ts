import type { Module } from "@ecomminux/admin";

const permission = "invoicing.view";

export default {
  pages: [{ address: "/invoicing/orders/$order/documents/$id", title: { en: "Document" }, permission, menu: false, content: () => import("./document.tsx") }],
  parts: [
    { place: "sales.order.panels", permission, order: 20, content: () => import("./of-order.tsx") },
    { place: "catalog.market.panels", permission, order: 50, content: () => import("./of-market.tsx") },
  ],
} satisfies Module;
