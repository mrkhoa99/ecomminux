import type { Module } from "@ecomminux/admin";

export default {
  parts: [{ place: "sales.order.panels", permission: "payment.view", order: 10, content: () => import("./of-order.tsx") }],
} satisfies Module;
