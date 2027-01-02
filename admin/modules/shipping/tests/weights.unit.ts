import assert from "node:assert/strict";
import { test } from "node:test";
import { type Before, begin, onPage, removed, toWeights } from "../weights.ts";

const before: Before[] = [{ variant: "1", grams: 300 }, { variant: "2" }, { variant: "3", grams: 1200 }];

test("only what is different is sent, and an empty field takes the weight away", () => {
  assert.deepEqual(begin(before).grams, ["300", "", "1200"]);
  assert.deepEqual(toWeights(before, [" 300 ", " ", "1200"]).weights, []);
  assert.deepEqual(toWeights(before, ["", "50", "1200"]).weights, [{ variant: "1", grams: null }, { variant: "2", grams: 50 }]);
});

test("what is no weight never takes one away, and is refused by the shop", () => {
  // The shop refuses 0.
  for (const text of ["1.5 kg", "1,000", "1.5", "-5", "0", "1e3", "1000000001", "99999999999999999999"])
    assert.deepEqual(toWeights(before, [text, "", "1200"]).weights, [{ variant: "1", grams: 0 }], text);
  assert.equal(toWeights(before, ["1000000000", "", "1200"]).weights[0]?.grams, 1_000_000_000);
});

test("a problem of the shop finds its line", () => {
  const { places } = toWeights(before, ["300", "x", "7"]);
  assert.equal(onPage("weights[0].grams", places), "grams[1]");
  assert.equal(onPage("weights[1].variant", places), "grams[2]");
  for (const other of ["weights", "weights[7].grams"]) assert.equal(onPage(other, places), other);
});

test("a variant that never had a weight loses none", () => {
  assert.equal(removed(before, ["", "", " "]), 2);
  assert.equal(removed(before, ["1", "", "x"]), 0);
});
