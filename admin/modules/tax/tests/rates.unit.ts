import assert from "node:assert/strict";
import { test } from "node:test";
import { begin, byTime, newLine, toField, toRates } from "../rates.ts";

const old = { class: "standard", percent: "19", starts_at: null };
const middle = { class: "standard", percent: "16", starts_at: "2027-06-30T22:00:00Z" };
const last = { class: "standard", percent: "18", starts_at: "2028-01-01T00:00:30Z" };
const books = { class: "books", percent: "5.5", starts_at: null };

test("the newest rate that has begun counts, in every order", () => {
  for (const rates of [[old, middle, last, books], [last, books, middle, old]]) {
    const at = (time: string) => byTime(rates, Date.parse(time));
    const now = (time: string) => Object.fromEntries(at(time).now.map((one) => [one.class, one.percent]));
    assert.deepEqual(now("2027-06-30T21:59:59Z"), { standard: "19", books: "5.5" });
    assert.deepEqual(now("2027-06-30T22:00:00Z"), { standard: "16", books: "5.5" });
    assert.deepEqual(at("2027-07-01T00:00:00Z").later, [last]);
  }
});

test("a start that nobody has changed stays exactly the same", () => {
  const country = { country: "DE", version: "3", rates: [old, last] };
  const { rates } = begin(country);
  // The field has no seconds.
  assert.deepEqual(toRates(rates), [{ class: "standard", percent: "19" }, last]);
  const [first = newLine(), second = newLine()] = rates;
  const changed = toRates([first, { ...second, starts_at: toField(middle.starts_at) }]);
  assert.equal(Date.parse(changed[1]?.starts_at ?? ""), Date.parse(middle.starts_at));
  assert.equal(toRates([first, { ...second, starts_at: "" }])[1]?.starts_at, undefined);
});

test("a percent stays as it was written", () => {
  for (const percent of ["5,5", "7.0000", "x"]) assert.equal(toRates([{ ...newLine("a"), percent }])[0]?.percent, percent);
  assert.deepEqual(begin(null).rates, [newLine("standard")]);
});
