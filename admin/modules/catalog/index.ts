import type { Actions, Columns, components, Fields, Filters, Module, Panels, paths } from "@ecomminux/admin";

export type Product = paths["/v1/admin/catalog/products/{id}"]["get"]["responses"][200]["content"]["application/json"];
/** The same names as in the API. The address of the page has them too. */
export type ProductFilter = NonNullable<paths["/v1/admin/catalog/products"]["get"]["parameters"]["query"]>;

export type Market = paths["/v1/admin/catalog/markets"]["get"]["responses"][200]["content"]["application/json"]["items"][number];

declare module "@ecomminux/admin" {
  interface Places {
    "catalog.products.columns": Columns<components["schemas"]["CatalogListedProduct"]>;
    "catalog.products.filters": Filters<ProductFilter>;
    "catalog.product.panels": Panels<Product>;
    "catalog.product.fields": Fields<Product>;
    "catalog.product.actions": Actions<Product>;
    "catalog.market.panels": Panels<Market>;
  }
}

const title = { en: "Products" };
const markets = { en: "Markets" };
const permission = "catalog.view";

export default {
  pages: [
    { address: "/catalog/products", title, permission, menu: 10, content: () => import("./products.tsx") },
    { address: "/catalog/products/new", title, permission: "catalog.edit", menu: false, content: () => import("./product/new.tsx") },
    { address: "/catalog/products/$id", title, permission, menu: false, content: () => import("./product/edit.tsx") },
    { address: "/catalog/markets", title: markets, permission, menu: 800, content: () => import("./market/markets.tsx") },
    { address: "/catalog/markets/new", title: markets, permission: "catalog.manage_markets", menu: false, content: () => import("./market/new.tsx") },
    { address: "/catalog/markets/$id", title: markets, permission, menu: false, content: () => import("./market/market.tsx") },
  ],
  places: {
    "catalog.products.columns": { kind: "columns", about: "The list of products. Gives the listed product" },
    "catalog.products.filters": { kind: "filters", about: "The list of products. Changes what it asks the API for" },
    "catalog.product.panels": { kind: "panels", about: "Below a product, such as for its stock. Gives the saved product" },
    "catalog.product.fields": { kind: "fields", about: "In the form of a product that exists. Gives the saved product" },
    "catalog.product.actions": { kind: "actions", about: "Beside the state of a product. Gives the saved product" },
    "catalog.market.panels": { kind: "panels", about: "On the page of a market, such as for its locations. Gives the market" },
  },
} satisfies Module;
