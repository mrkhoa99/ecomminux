/** `npm run look` finds what can be measured, and says nothing about good pages. */
import { expect, test } from "@playwright/test";
import { existsSync } from "node:fs";
import { lookAt, type State } from "../look-at.ts";
import { owner, signIn } from "./people.ts";
import { buy, sell } from "./selling.ts";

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

for (const address of ["/ten_mistakes/good", "/", "/access/staff", "/catalog/products", "/catalog/products/new", "/gift_cards"]) {
  test(`nothing is wrong with ${address}`, async ({ page, context }, info) => {
    await signIn(page, await owner());
    const { findings, pictures } = await lookAt(context, { address, folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
    expect(pictures.length).toBeGreaterThanOrEqual(5);
  });
}

test("nothing is wrong with the orders", async ({ page, context }, info) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 2 }], { email: "look@example.com" });
  const { data } = await olga.shop.GET("/v1/admin/sales/orders", { params: { query: { find: number } } });
  await signIn(page, olga);
  for (const address of ["/sales/orders", `/sales/orders/${data?.items[0]?.id}`]) {
    const { findings } = await lookAt(context, { address, folder: info.outputPath("look") });
    expect(findings.filter(isNotOnPurpose)).toEqual([]);
  }
});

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
