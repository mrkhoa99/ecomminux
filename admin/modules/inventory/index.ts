import type { Module } from "@ecomminux/admin";

const permission = "inventory.view";

export default {
  pages: [
    { address: "/inventory/stock", title: { en: "Stock" }, permission, menu: 12, content: () => import("./stock.tsx") },
    { address: "/inventory/products/$product/variants/$variant", title: { en: "Stock" }, permission, menu: false, content: () => import("./variant.tsx") },
    { address: "/inventory/products/$product/count", title: { en: "Count" }, permission: "inventory.edit", menu: false, content: () => import("./count.tsx") },
  ],
  parts: [{ place: "catalog.product.panels", permission, order: 10, content: () => import("./of-product.tsx") }],
} satisfies Module;
