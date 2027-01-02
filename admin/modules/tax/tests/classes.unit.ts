import assert from "node:assert/strict";
import { test } from "node:test";
import { choices, without } from "../classes.ts";
import type { Country } from "../rates.ts";

const now = Date.parse("2027-01-02T00:00:00Z");
const country = (code: string, ...rates: [name: string, start?: string][]): Country => ({
  country: code,
  version: "1",
  rates: rates.map(([name, start]) => ({ class: name, percent: "5", starts_at: start ?? null })),
});
const all = [
  country("FR", ["standard"], ["books"]),
  country("DE", ["standard"], ["books", "2027-02-01T00:00:00Z"]),
  country("IT", ["standard"], ["food"]),
];

test("staff choose from the classes of all countries, and the one of the product stays", () => {
  assert.deepEqual(choices(all, "standard"), ["standard", "books", "food"]);
  assert.deepEqual(choices(all, "gone"), ["standard", "books", "food", "gone"]);
  assert.deepEqual(choices([], "standard"), ["standard"]);
});

test("a country without the class, or where it begins later, has the standard rate", () => {
  assert.deepEqual(without(all, "books", now), ["DE", "IT"]);
  assert.deepEqual(without(all, "books", Date.parse("2027-03-01T00:00:00Z")), ["IT"]);
  assert.deepEqual(without(all, "gone", now), ["FR", "DE", "IT"]);
  assert.deepEqual(without(all, "standard", now), []);
});
