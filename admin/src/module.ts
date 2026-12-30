/** The pages of the admin itself. All others come from modules. */
import type { Module } from "./places.ts";
import { texts } from "./texts/index.ts";

export default {
  pages: [
    { address: "/", title: texts.start.title, menu: 0, content: () => import("./pages/start.tsx") },
    { address: "/components", title: texts.components.title, menu: false, content: () => import("./pages/components.tsx") },
  ],
  places: {
    "admin.start.panels": { kind: "panels", about: "The first page. Gives the person who is signed in" },
    "admin.components.panels": { kind: "panels", about: "To try a panel. Gives an example product" },
    "admin.components.columns": { kind: "columns", about: "To try a column. Gives an example product" },
    "admin.components.filters": { kind: "filters", about: "To try a filter, by the name of example products" },
    "admin.components.fields": { kind: "fields", about: "To try more fields in a form. Gives an example product" },
    "admin.components.actions": { kind: "actions", about: "To try a button. Gives an example product" },
  },
} satisfies Module;
