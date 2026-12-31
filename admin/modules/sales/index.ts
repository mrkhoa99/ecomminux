import type { Actions, Columns, components, Filters, Module, Panels, paths } from "@ecomminux/admin";

export type Order = paths["/v1/admin/sales/orders/{order}"]["get"]["responses"][200]["content"]["application/json"];
export type ListedOrder = components["schemas"]["SalesOrderSummary"];
/** The same names as in the API. The address of the page has them too. */
export type OrderFilter = NonNullable<paths["/v1/admin/sales/orders"]["get"]["parameters"]["query"]>;

declare module "@ecomminux/admin" {
  interface Places {
    "sales.orders.columns": Columns<ListedOrder>;
    "sales.orders.filters": Filters<OrderFilter>;
    "sales.order.panels": Panels<Order>;
    "sales.order.actions": Actions<Order>;
  }
}

const title = { en: "Orders" };
const permission = "sales.view";

export default {
  pages: [
    { address: "/sales/orders", title, permission, menu: 5, content: () => import("./orders.tsx") },
    { address: "/sales/orders/$id", title, permission, menu: false, content: () => import("./order/order.tsx") },
  ],
  parts: [
    { place: "sales.order.actions", permission: "sales.cancel", order: 90, content: () => import("./order/cancel.tsx") },
    { place: "customer.account.panels", permission, order: 10, content: () => import("./of-customer.tsx") },
  ],
  places: {
    "sales.orders.columns": { kind: "columns", about: "The list of orders. Gives the listed order" },
    "sales.orders.filters": { kind: "filters", about: "The list of orders. Changes what it asks the API for" },
    "sales.order.panels": { kind: "panels", about: "Below an order, such as for its payment. Gives the order" },
    "sales.order.actions": { kind: "actions", about: "Below the title of an order. Gives the order" },
  },
} satisfies Module;
