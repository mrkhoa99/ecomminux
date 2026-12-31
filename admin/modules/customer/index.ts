import type { Actions, Columns, Module, Panels, paths } from "@ecomminux/admin";

export type Customer = paths["/v1/admin/customer/accounts/{id}"]["get"]["responses"][200]["content"]["application/json"];
/** The same names as in the API. The address of the page has them too. */
export type CustomerFilter = NonNullable<paths["/v1/admin/customer/accounts"]["get"]["parameters"]["query"]>;

declare module "@ecomminux/admin" {
  interface Places {
    "customer.accounts.columns": Columns<Customer>;
    "customer.account.panels": Panels<Customer>;
    "customer.account.actions": Actions<Customer>;
  }
}

const title = { en: "Customers" };
const permission = "customer.view";

export default {
  pages: [
    { address: "/customer/accounts", title, permission, menu: 8, content: () => import("./accounts.tsx") },
    { address: "/customer/accounts/$id", title, permission, menu: false, content: () => import("./account.tsx") },
  ],
  parts: [
    { place: "customer.account.actions", permission: "customer.export", order: 80, content: () => import("./export.tsx") },
    { place: "customer.account.actions", permission: "customer.delete", order: 90, content: () => import("./delete.tsx") },
  ],
  places: {
    "customer.accounts.columns": { kind: "columns", about: "The list of customers. Gives the customer" },
    "customer.account.panels": { kind: "panels", about: "Below a customer, such as for the orders. Gives the customer" },
    "customer.account.actions": { kind: "actions", about: "Below the name of a customer. Gives the customer" },
  },
} satisfies Module;
