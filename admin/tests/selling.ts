/** A shop that sells, and guests who buy. Everything goes over the API, as in a real shop. */
import { randomUUID } from "node:crypto";
import { connect, type Shop } from "@ecomminux/client";

const channel = "default";
const path = { channel };
const usd = (amount: string) => ({ amount, currency: "USD" });
const address = () => process.env["SHOP_ADDRESS"] ?? "";

interface Answer<T> {
  data?: T;
  error?: unknown;
}
async function done<T>(asked: Promise<Answer<T>>): Promise<T> {
  const { data, error } = await asked;
  if (error !== undefined) throw new Error(JSON.stringify(error));
  return data as T;
}

/** Opens the market and the channel of a new shop, once. Gives the location of the goods. */
export async function openShop(shop: Shop): Promise<string> {
  const market = (await done(shop.GET("/v1/admin/catalog/markets"))).items[0];
  const known = (await done(shop.GET("/v1/admin/catalog/channels"))).items.find((one) => one.code === channel);
  if (!market || !known) throw new Error("the shop has no default channel");
  const at = { market: market.id };
  const place = await done(shop.POST("/v1/admin/inventory/locations", { body: { code: "main", name: "Main" } }));
  await done(shop.PUT("/v1/admin/inventory/markets/{market}/locations", { params: { path: at }, body: { locations: [place.id] } }));
  await done(shop.PUT("/v1/admin/tax/markets/{market}", { params: { path: at }, body: { prices_include_tax: false } }));
  await done(shop.PUT("/v1/admin/tax/countries/{country}", { params: { path: { country: "US" } }, body: { rates: [{ class: "standard", percent: "10" }] } }));
  await done(shop.POST("/v1/admin/shipping/methods", { body: { market: market.id, code: "standard", name: "Standard", active: true, rates: [{ price: usd("5.00") }] } }));
  const methods = [{ provider: "test", name: "Card" }, { provider: "cash_on_delivery", name: "Pay at the door" }];
  await done(shop.PUT("/v1/admin/payment/markets/{market}", { params: { path: at }, body: { methods } }));
  const seller = { name: "Mugs Ltd", street: "2 Port Street", city: "New York", postcode: "10002", country: "US", tax_number: "US123456", invoice_prefix: "INV-", credit_prefix: "CN-" };
  await done(shop.PUT("/v1/admin/invoicing/markets/{market}/seller", { params: { path: at }, body: seller }));
  await done(shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id: market.id } }, body: { version: market.version, open: true } }));
  await done(shop.PATCH("/v1/admin/catalog/channels/{channel}", { params: { path }, body: { version: known.version, open: true } }));
  return place.id;
}

/** A product that can be bought, with a hundred pieces of each colour. Gives the ID of its first variant. */
export async function sell(shop: Shop, name: string, price: string, colours: string[] = []): Promise<string> {
  const sku = () => randomUUID().slice(0, 12);
  const options = colours.length > 0 ? [{ name: "Colour", values: colours }] : [];
  const variants = colours.length > 0 ? colours.map((one) => ({ sku: sku(), values: { Colour: one } })) : [{ sku: sku(), values: {} }];
  const body = { name, options, variants };
  const { id } = await done(shop.POST("/v1/admin/catalog/products", { body }));
  const product = await done(shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } }));
  const all = product.variants.map((one) => one.id);
  await done(shop.PUT("/v1/admin/catalog/products/{id}/state", { params: { path: { id } }, body: { version: product.version, state: "active" } }));
  const [market] = (await done(shop.GET("/v1/admin/catalog/markets"))).items;
  const at = { market: market?.id ?? "" };
  await done(shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params: { path: at }, body: { prices: all.map((variant) => ({ variant, price: usd(price) })) } }));
  await done(shop.PUT("/v1/admin/shipping/weights", { body: { weights: all.map((variant) => ({ variant, grams: 300 })) } }));
  const [location = ""] = (await done(shop.GET("/v1/admin/inventory/markets/{market}/locations", { params: { path: at } }))).locations;
  const changes = all.map((variant) => ({ variant, change: 100 }));
  await done(shop.POST("/v1/admin/inventory/locations/{id}/changes", { params: { path: { id: location } }, body: { changes, reason: "other" } }));
  return all[0] ?? "";
}

/** For the address of its page. */
export async function idOf(shop: Shop, number: string): Promise<string> {
  const { items } = await done(shop.GET("/v1/admin/sales/orders", { params: { query: { find: number } } }));
  return items[0]?.id ?? "";
}

/** Somebody with an account. `shop` is the shop as this customer. */
export async function register(name: string, email: string): Promise<{ id: string; session: string; shop: Shop }> {
  const { customer, session } = await done(connect({ address: address() }).POST("/v1/customer/accounts", { body: { name, email, password: "a horse and a mug" } }));
  return { id: customer, session, shop: connect({ address: address(), key: session }) };
}

export interface Buyer {
  name?: string;
  email: string;
  /** `decline` for a payment that does not work. */
  token?: string;
  /** Another way to pay, which needs no token, such as `cash_on_delivery`. */
  provider?: string;
  /** Of a customer. Without it, a guest buys. */
  session?: string;
}

/** A guest or a customer buys. Gives the number of the order. */
export async function buy(lines: readonly { variant: string; quantity: number }[], { name = "Ada Example", email, token = "approve", provider, session }: Buyer): Promise<string> {
  const guest = session
    ? connect({ address: address(), key: session })
    : connect({ address: address(), visitor: (await done(connect({ address: address() }).POST("/v1/kernel/visitors"))).visitor });
  for (const body of lines) await done(guest.POST("/v1/cart/channels/{channel}/lines", { params: { path }, body }));
  await done(guest.PUT("/v1/checkout/channels/{channel}/address", { params: { path }, body: { country: "US", postcode: "10001" } }));
  await done(guest.PUT("/v1/checkout/channels/{channel}/shipping_method", { params: { path }, body: { method: "standard" } }));
  const totals = await done(guest.GET("/v1/checkout/channels/{channel}", { params: { path } }));
  if (!totals.total) throw new Error(`the cart is not complete: ${totals.missing.join(", ")}`);
  const body = { total: totals.total, email, name, street: "1 Long Road", city: "New York", payment: provider ? { provider } : { provider: "test", token } };
  const { number } = await done(guest.POST("/v1/sales/channels/{channel}/orders", { params: { path }, body }));
  await done(guest.POST("/v1/sales/my-orders/{number}/payment", { params: { path: { number } }, body: {} }));
  return number;
}
