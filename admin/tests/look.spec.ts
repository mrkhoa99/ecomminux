/** `npm run look` finds what can be measured, and says nothing about good pages. */
import { expect, test } from "@playwright/test";
import { existsSync } from "node:fs";
import { lookAt, type State } from "../look-at.ts";
import { owner, signIn } from "./people.ts";
import { buy, idOf, register, sell } from "./selling.ts";

test.use({ baseURL: "http://127.0.0.1:4101" });
test.setTimeout(60_000);

/** The module `broken_parts` is in this admin too, and the browser writes its errors down. */
const isNotOnPurpose = ({ what }: { what: string }) => !what.includes("a mistake on purpose");

const mistakes: [name: string, state: State, what: RegExp][] = [
  ["mouse", "keyboard", /“More about this” can be clicked, but the keyboard does not reach it/],
  ["wide", "phone", /wider than the screen, because of <div> “A plan of the warehouse”/],
  ["focus", "keyboard", /nobody can see that <a> “Back” has the focus/],
  ["label", "normal", /Form elements must have labels/],
  ["dark", "dark", /color contrast/],
  ["long", "long texts", /is cut off/],
  ["empty", "empty", /with nothing to show/],
  ["loading", "loading", /has not answered/],
  ["error", "error", /has refused/],
  ["order", "keyboard", /“Second” has a position of its own/],
];

for (const [name, state, what] of mistakes) {
  test(`the mistake "${name}" is found`, async ({ page, context }, info) => {
    await signIn(page, await owner());
    const { findings } = await lookAt(context, { address: `/ten_mistakes/${name}`, folder: info.outputPath("look") });
    expect(findings.filter((one) => one.state === state).map((one) => one.what).join("\n")).toMatch(what);
    expect(findings.every(({ picture }) => existsSync(picture))).toBe(true);
  });
}

for (const address of ["/ten_mistakes/good", "/", "/access/staff", "/catalog/products", "/catalog/products/new", "/catalog/markets", "/catalog/markets/new", "/catalog/markets/1", "/inventory/locations", "/tax/countries", "/tax/countries/US", "/shipping/markets/1/new", "/payment/markets/1", "/gift_cards"]) {
  test(`nothing is wrong with ${address}`, async ({ page, context }, info) => {
    await signIn(page, await owner());
    const { findings, pictures } = await lookAt(context, { address, folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
    expect(pictures.length).toBeGreaterThanOrEqual(5);
  });
}

type AboutOrder = [name: string, address: (order: string, document: string) => string];
const aboutOrders: AboutOrder[] = [
  ["the list of orders", () => "/sales/orders"],
  ["an order", (order) => `/sales/orders/${order}`],
  ["the orders to send", () => "/fulfilment/open-orders"],
  ["sending a parcel", (order) => `/fulfilment/orders/${order}/send`],
  ["an invoice", (order, document) => `/invoicing/orders/${order}/documents/${document}`],
];

for (const [name, address] of aboutOrders) {
  test(`nothing is wrong with ${name}`, async ({ page, context }, info) => {
    const olga = await owner();
    const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 2 }], { email: "look@example.com" });
    const order = await idOf(olga.shop, number);
    const documents = async () => (await olga.shop.GET("/v1/admin/invoicing/orders/{order}/documents", { params: { path: { order } } })).data?.documents ?? [];
    // The shop writes the invoice a moment later.
    await expect.poll(async () => (await documents()).length, { timeout: 15_000 }).toBe(1);
    await signIn(page, olga);
    const { findings } = await lookAt(context, { address: address(order, (await documents())[0]?.id ?? ""), folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
  });
}

for (const [name, end] of [["stock of a location", "stock"], ["stock of a variant", "variant"], ["counting", "count"], ["prices", "prices"], ["missing prices", "missing"], ["weights", "weights"], ["page of a product", "product"]] as const) {
  test(`nothing is wrong with the ${name}`, async ({ page, context }, info) => {
    const olga = await owner();
    const variant = await sell(olga.shop, "Blue mug", "12.50", ["Blue", "Red"]);
    await buy([{ variant, quantity: 2 }], { email: "look@example.com" });
    const { data } = await olga.shop.GET("/v1/admin/catalog/products", { params: { query: { find: "Blue mug", limit: 100 } } });
    const products = await Promise.all((data?.items ?? []).map(({ id }) => olga.shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } })));
    const product = products.find((one) => one.data?.variants.some((other) => other.id === variant))?.data?.id ?? "";
    await signIn(page, olga);
    const address = { stock: "/inventory/stock", variant: `/inventory/products/${product}/variants/${variant}`, count: `/inventory/products/${product}/count`, prices: `/pricing/products/${product}`, missing: "/pricing/missing", weights: `/shipping/products/${product}`, product: `/catalog/products/${product}` }[end];
    const { findings } = await lookAt(context, { address, folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
  });
}

for (const name of ["the list of customers", "a customer"]) {
  test(`nothing is wrong with ${name}`, async ({ page, context }, info) => {
    const olga = await owner();
    const email = `look-${Date.now()}@example.com`;
    const { id, session, shop } = await register("Ada Example", email);
    await shop.POST("/v1/customer/addresses", { body: { address: { name: "Ada Example", street: "1 Long Road", city: "New York", postcode: "10001", country: "US" } } });
    await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 2 }], { email, session });
    await signIn(page, olga);
    const address = name === "a customer" ? `/customer/accounts/${id}` : "/customer/accounts";
    const { findings } = await lookAt(context, { address, folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
  });
}

test("a dialog is opened first, and it changes nothing in the shop by itself", async ({ page, context }, info) => {
  const olga = await owner();
  await signIn(page, olga);
  const changes: string[] = [];
  context.on("request", (request) => {
    if (request.method() !== "GET") changes.push(`${request.method()} ${request.url()}`);
  });
  const { findings, keyboard } = await lookAt(context, { address: "/components", click: ["Open the dialog"], folder: info.outputPath("look") });
  expect(keyboard).toEqual(["<button> “Cancel”", "<button> “Remove”"]);
  expect(findings.filter(isNotOnPurpose)).toEqual([]);
  expect(changes).toEqual([]);
});
