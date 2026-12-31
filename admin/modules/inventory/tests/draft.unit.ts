import assert from "node:assert/strict";
import { test } from "node:test";
import { type Before, begin, type Happened, onPage, toCorrection, toCount } from "../draft.ts";

const before: Before[] = [
  { variant: "1", level: { quantity: 5, version: "3" } },
  { variant: "2" },
  { variant: "3", level: { quantity: 0, version: "1" } },
];
const count = (...quantities: string[]) => toCount(before, { quantities, note: " " });

test("a count has only what is different, with the version that was read", () => {
  assert.deepEqual(begin(before).quantities, ["5", "", "0"]);
  assert.deepEqual(count("5", "", "0").body, { levels: [] });
  // Zero is a count, and an empty field is none.
  assert.deepEqual(count("", "0", " 7 ").body, { levels: [{ variant: "2", quantity: 0 }, { variant: "3", quantity: 7, version: "1" }] });
});

test("a problem of the shop finds its line", () => {
  const { places } = count("5", "x", "7");
  assert.equal(onPage("levels[0].quantity", places), "quantities[1]");
  assert.equal(onPage("levels[1].variant", places), "quantities[2]");
  for (const other of ["levels", "note", "levels[7].quantity"]) assert.equal(onPage(other, places), other);
});

test("what has happened decides if pieces are added", () => {
  const change = (happened: Happened, pieces = "2") => toCorrection("1", { happened, pieces, note: "" });
  assert.deepEqual(change("received"), { changes: [{ variant: "1", change: 2 }], reason: "received" });
  assert.deepEqual(change("damaged"), { changes: [{ variant: "1", change: -2 }], reason: "damaged" });
  assert.deepEqual([change("other_more"), change("other_less")].map((one) => [one.reason, one.changes[0]?.change]), [["other", 2], ["other", -2]]);
  assert.equal(toCorrection("1", { happened: "lost", pieces: "1", note: "Water" }).note, "Water");
});

test("what is no number is refused by the shop, and never sent as another one", () => {
  for (const wrong of ["", "two", "1.5", "-2", "1e3", "2 3", "99999999999"]) {
    assert.ok(Object.is(toCorrection("1", { happened: "lost", pieces: wrong, note: "" }).changes[0]?.change, 0), wrong);
    if (wrong) assert.equal(count("5", wrong, "0").body.levels[0]?.quantity, -1, wrong);
  }
});
