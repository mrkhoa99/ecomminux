import assert from "node:assert/strict";
import { test } from "node:test";
import { check, find, type Found, list, namesInShop } from "../modules.ts";
import type { Module } from "../src/places.ts";

/** The types refuse most of these mistakes too. */
const made = (name: string, module: object): Found => ({ name, file: "", module: module as Module });
const content = () => Promise.reject(new Error("is not loaded"));
const place = { kind: "panels", about: "A place" };
const shop = made("sales", { pages: [{ address: "/sales/$id", title: "", content }], places: { "sales.order.panels": place } });

test("modules that fit together", () => {
  const cards = made("gift_cards", {
    pages: [{ address: "/gift_cards", title: "", content }],
    parts: [{ place: "sales.order.panels", content }],
  });
  assert.deepEqual(check([shop, cards]), { wrong: [], soon: [] });
  assert.match(list([shop, cards]), /sales\.order\.panels \(panels\)\n {2}A place\n {2}in it: gift_cards/);
});

test("a place that does not exist is named, with its module", () => {
  const { wrong } = check([shop, made("gift_cards", { parts: [{ place: "sales.orders.panels", content }] })]);
  assert.equal(wrong.length, 1);
  assert.match(wrong[0] ?? "", /^gift_cards: there is no place "sales\.orders\.panels"/);
});

test("a place that ends names the new one", () => {
  const old = made("sales", { places: { "sales.old.panels": { ...place, ended: "sales.new.panels" }, "sales.new.panels": place } });
  const cards = made("gift_cards", { parts: [{ place: "sales.old.panels", content }] });
  const { wrong, soon } = check([old, cards]);
  assert.deepEqual(wrong, []);
  assert.deepEqual(soon, ['gift_cards: the place "sales.old.panels" will end. Use "sales.new.panels"']);
  const nowhere = made("sales", { places: { "sales.old.panels": { ...place, ended: "sales.new.panels" } } });
  assert.match(check([nowhere]).wrong[0] ?? "", /names "sales\.new\.panels" as the new one, which does not exist/);
});

test("equal addresses name both modules", () => {
  const { wrong } = check([shop, made("gift_cards", { pages: [{ address: "/sales/$order", title: "", content }] })]);
  assert.match(wrong[0] ?? "", /^gift_cards: the page "\/sales\/\$order" has the same address as a page of sales/);
  assert.match(check([made("password", { pages: [{ address: "/password", title: "", content }] })]).wrong[0] ?? "", /of admin/);
});

test("names begin with the module", () => {
  const { wrong } = check([made("gift", { pages: [{ address: "/gift_cards", title: "", content }], places: { "sales.x": place } })]);
  assert.equal(wrong.length, 2);
});

test("only modules in the shop count", async () => {
  const cargo = '[package]\nname = "shop"\n\n[dependencies]\naccess.workspace = true\n# tax.workspace = true\nsales = { path = "x" }\n\n[dev-dependencies]\ntokio = "1"\n';
  assert.deepEqual(namesInShop(cargo), ["access", "sales"]);
  const names = (await find("tests/modules/broken_parts,examples/gift_cards")).map(({ name }) => name);
  assert.deepEqual(names, ["admin", "access", "broken_parts", "catalog", "customer", "fulfilment", "gift_cards", "inventory", "invoicing", "payment", "pricing", "sales", "shipping", "tax"]);
});
