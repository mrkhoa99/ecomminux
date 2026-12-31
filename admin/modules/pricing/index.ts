import type { Module } from "@ecomminux/admin";

const permission = "pricing.view";

export default {
  pages: [
    { address: "/pricing/missing", title: { en: "Missing prices" }, permission, menu: 11, content: () => import("./missing.tsx") },
    { address: "/pricing/products/$product", title: { en: "Prices" }, permission: "pricing.edit", menu: false, content: () => import("./edit.tsx") },
  ],
  parts: [
    { place: "catalog.product.panels", permission, order: 5, content: () => import("./of-product.tsx") },
    { place: "catalog.market.panels", permission, order: 5, content: () => import("./of-market.tsx") },
  ],
} satisfies Module;
