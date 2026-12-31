import type { Module } from "@ecomminux/admin";

const title = { en: "Shipping method" };

export default {
  pages: [
    { address: "/shipping/markets/$market/new", title, permission: "shipping.edit", menu: false, content: () => import("./new.tsx") },
    { address: "/shipping/methods/$id", title, permission: "shipping.edit", menu: false, content: () => import("./method.tsx") },
  ],
  parts: [{ place: "catalog.market.panels", permission: "shipping.view", order: 30, content: () => import("./of-market.tsx") }],
} satisfies Module;
