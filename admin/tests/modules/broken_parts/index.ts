/** Mistakes that a page must survive. */
import type { Module } from "@ecomminux/admin";

export default {
  parts: [
    { place: "admin.components.panels", order: 10, content: () => import("./broken.tsx") },
    { place: "admin.components.panels", order: 30, content: () => import("./last.tsx") },
    { place: "access.staff.columns", title: "Broken", content: () => import("./broken.tsx") },
  ],
} satisfies Module;
