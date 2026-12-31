import assert from "node:assert/strict";
import { test } from "node:test";
import { type Before, begin, onPage, removed, toPrices } from "../draft.ts";

const before: Before[] = [
  { variant: "1", price: { amount: "12.50", version: "3" } },
  { variant: "2" },
  { variant: "3", price: { amount: "0.00", version: "1" } },
];
const change = (...amounts: string[]) => toPrices(before, amounts, "EUR");

test("only what is different is sent, with the version that was read", () => {
  assert.deepEqual(begin(before).amounts, ["12.50", "", "0.00"]);
  assert.deepEqual(change("12.50", " ", " 0.00 ").prices, []);
  assert.deepEqual(change("", "0", "7").prices, [
    { variant: "1", price: null, version: "3" },
    { variant: "2", price: { amount: "0", currency: "EUR" } },
    { variant: "3", price: { amount: "7", currency: "EUR" }, version: "1" },
  ]);
});

test("an amount stays as it was written", () => {
  for (const text of ["12,50", "1.123456", "999999999999.999999", "1e3", "-1"]) assert.equal(change("12.50", text, "0.00").prices[0]?.price?.amount, text);
});

test("a problem of the shop finds its line", () => {
  const { places } = change("12.50", "x", "7");
  assert.equal(onPage("prices[0].price", places), "amounts[1]");
  assert.equal(onPage("prices[1].variant", places), "amounts[2]");
  for (const other of ["prices", "market", "prices[7].price"]) assert.equal(onPage(other, places), other);
});

test("a variant that never had a price loses none", () => {
  assert.equal(removed(before, ["", "", " "]), 2);
  assert.equal(removed(before, ["1", "", "0"]), 0);
});
