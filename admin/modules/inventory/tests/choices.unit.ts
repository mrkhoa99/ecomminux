import assert from "node:assert/strict";
import { test } from "node:test";
import { fields, onPage, toLocations } from "../choices.ts";

test("there is a field for one more choice, if there is a location for it", () => {
  assert.deepEqual(fields([], 0), []);
  assert.deepEqual(fields([], 2), [""]);
  assert.deepEqual(fields(["7"], 2), ["7", ""]);
  assert.deepEqual(fields(["7", "8"], 2), ["7", "8"]);
});

test("empty choices are not sent, and a problem finds its field", () => {
  const { locations, places } = toLocations(["", "7", "", "7"]);
  assert.deepEqual(locations, ["7", "7"]);
  assert.equal(onPage("locations[1]", places), "locations[3]");
  assert.equal(onPage("locations", places), "locations");
});
