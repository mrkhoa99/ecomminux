import type { Module } from "@ecomminux/admin";

const title = { en: "Shipping method" };

export default {
  pages: [
    { address: "/shipping/markets/$market/new", title, permission: "shipping.edit", menu: false, content: () => import("./new.tsx") },
    { address: "/shipping/methods/$id", title, permission: "shipping.edit", menu: false, content: () => import("./method.tsx") },
    { address: "/shipping/products/$product", title: { en: "Weight" }, permission: "shipping.edit", menu: false, content: () => import("./weigh.tsx") },
  ],
  parts: [
    { place: "catalog.product.panels", permission: "shipping.view", order: 20, content: () => import("./of-product.tsx") },
    { place: "catalog.market.panels", permission: "shipping.view", order: 30, content: () => import("./of-market.tsx") },
  ],
} satisfies Module;
