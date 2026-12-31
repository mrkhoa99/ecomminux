/** The API of the shop, for pages on the server and in the browser. */
import { connect, type components, type paths } from "@ecomminux/client";

export const channel = process.env["NEXT_PUBLIC_CHANNEL"] || "default";
export type Listed = components["schemas"]["SearchListedProduct"];
export type Product = paths["/v1/search/products/{id}"]["get"]["responses"][200]["content"]["application/json"];
export type Money = { amount: string; currency: string };

const isBrowser = typeof window !== "undefined";
let visitor: Promise<string> | undefined;

/** Who this browser is for the shop. It opens the cart and the orders, so it is kept like a password. */
export function visitorOf(): Promise<string> {
  visitor ??= (async () => {
    const known = localStorage.getItem("visitor");
    if (known) return known;
    const { data } = await connect({ address: location.origin }).POST("/v1/kernel/visitors");
    if (!data) throw new Error("no visitor");
    localStorage.setItem("visitor", data.visitor);
    return data.visitor;
  })();
  visitor.catch(() => (visitor = undefined));
  return visitor;
}

export const shop = connect({ address: isBrowser ? location.origin : (process.env["SHOP_ADDRESS"] ?? "http://127.0.0.1:4000") });
export const mine = async () => connect({ address: location.origin, visitor: await visitorOf() });

export const showMoney = ({ amount, currency }: Money) => new Intl.NumberFormat("en", { style: "currency", currency }).format(amount as Intl.StringNumericLiteral);
