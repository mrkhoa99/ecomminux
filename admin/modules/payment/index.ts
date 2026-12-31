import type { Module } from "@ecomminux/admin";

const permission = "payment.view";

export default {
  pages: [{ address: "/payment/markets/$market", title: { en: "Payment methods" }, permission: "payment.edit", menu: false, content: () => import("./methods.tsx") }],
  parts: [
    { place: "sales.order.panels", permission, order: 10, content: () => import("./of-order.tsx") },
    { place: "catalog.market.panels", permission, order: 40, content: () => import("./of-market.tsx") },
  ],
} satisfies Module;
