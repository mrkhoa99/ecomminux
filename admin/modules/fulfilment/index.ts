import type { Module } from "@ecomminux/admin";

const permission = "fulfilment.view";

export default {
  pages: [
    { address: "/fulfilment/open-orders", title: { en: "To send" }, permission, menu: 6, content: () => import("./open-orders.tsx") },
    { address: "/fulfilment/orders/$id/send", title: { en: "Send a parcel" }, permission: "fulfilment.send", menu: false, content: () => import("./send.tsx") },
  ],
  parts: [{ place: "sales.order.panels", permission, order: 5, content: () => import("./of-order.tsx") }],
} satisfies Module;
