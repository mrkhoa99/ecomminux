import type { Module } from "@ecomminux/admin";

const title = { en: "Tax" };
const permission = "tax.view";

export default {
  pages: [
    { address: "/tax/countries", title, permission, menu: 820, content: () => import("./countries.tsx") },
    { address: "/tax/countries/$country", title, permission: "tax.edit", menu: false, content: () => import("./country.tsx") },
  ],
  parts: [
    { place: "catalog.product.panels", permission, order: 30, content: () => import("./of-product.tsx") },
    { place: "catalog.market.panels", permission, order: 20, content: () => import("./of-market.tsx") },
  ],
} satisfies Module;
