import assert from "node:assert/strict";
import { test } from "node:test";
import { begin, changes, codes, onPage, versionFor } from "../market/draft.ts";

const market = { id: "2", version: "4", code: "eu", name: "Europe", currency: "EUR", countries: ["DE", "FR"], rest: false, offers_all: true, open: false, time_zone: "Europe/Paris" };
const before = begin(market, "UTC");

test("countries are read in every usual way of writing", () => {
  assert.deepEqual(codes(" de, FR;it\nes ,"), ["DE", "FR", "IT", "ES"]);
  assert.deepEqual(codes(" , "), []);
});

test("only what is different is sent", () => {
  assert.deepEqual(changes(before, { ...before, countries: "de fr", currency: " eur " }), {});
  assert.deepEqual(changes(before, { ...before, name: "EU", offers_all: false }), { name: "EU", offers_all: false });
  // A market for all other countries has no list, also if one is still in the field.
  assert.deepEqual(changes(before, { ...before, rest: true }), { rest: true, countries: [] });
});

test("the problems of single countries come to their field, with their codes", () => {
  const problems = [
    { field: "countries[0]", code: "taken", message: "Another market has it" },
    { field: "name", code: "required", message: "Enter a name" },
    { field: "countries[2]", code: "invalid", message: "No country" },
  ];
  const found = onPage(problems, ["DE", "FR", "XX"]);
  assert.deepEqual(found.map((one) => [one.field, one.message]), [["name", "Enter a name"], ["countries", "DE: Another market has it. XX: No country"]]);
  assert.deepEqual(onPage([{ field: "countries", code: "invalid", message: "No list" }], []).map((one) => one.message), ["No list"]);
});

test("a newer version is sent only if the settings are those that were read", () => {
  assert.equal(versionFor(market, { ...market, version: "5", open: true }), "5");
  assert.equal(versionFor(market, { ...market, version: "5", name: "EU" }), "4");
});
