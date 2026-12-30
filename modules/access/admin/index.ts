import type { Columns, components, Module } from "@ecomminux/admin";

declare module "@ecomminux/admin" {
  interface Places {
    "access.staff.columns": Columns<components["schemas"]["AccessListedStaff"]>;
  }
}

export default {
  pages: [
    { address: "/access/staff", title: { en: "Staff" }, permission: "access.manage", menu: 900, content: () => import("./staff.tsx") },
  ],
  places: {
    "access.staff.columns": { kind: "columns", about: "The list of staff. Gives the staff member" },
  },
} satisfies Module;
