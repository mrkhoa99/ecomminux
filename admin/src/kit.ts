/** The package `@ecomminux/admin`: everything that modules may use. Something here changes only with a new major version. */
/** The types of the API, such as `components["schemas"]["AccessListedStaff"]`. */
export type { components, paths } from "@ecomminux/client";
export * from "./components/index.ts";
export { Place, useColumns } from "./parts.tsx";
export * from "./places.ts";
export { ask, askAll, askIfThere, Refused, sendTo, shop, useChange, useMe } from "./shop.ts";
export { showCountry, showMoney, showTime } from "./show.ts";
export { choose } from "./texts/index.ts";
