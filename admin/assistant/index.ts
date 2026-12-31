import type { Module } from "@ecomminux/admin";

/** Only with the server of the folder `agents`, so a shop adds it by itself: `ADMIN_MODULES=assistant`. */
export default {
  pages: [{ address: "/assistant", title: { en: "Assistant" }, permission: "sales.view", menu: 3, content: () => import("./chat.tsx") }],
} satisfies Module;
