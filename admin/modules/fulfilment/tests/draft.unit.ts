import assert from "node:assert/strict";
import { test } from "node:test";
import { onPage, toLines } from "../draft.ts";

const draft = (...quantities: string[]) => ({ carrier: "", tracking: "", lines: quantities.map((quantity, n) => ({ variant: String(n + 1), quantity })) });

test("what stays is not in the request, and a problem finds its line", () => {
  const { lines, places } = toLines(draft("0", "2", " ", " 3 ", "00"));
  assert.deepEqual(lines, [{ variant: "2", quantity: 2 }, { variant: "4", quantity: 3 }]);
  assert.equal(onPage("lines[1].quantity", places), "lines[3].quantity");
  assert.equal(onPage("lines[0].variant", places), "lines[1].quantity");
  for (const other of ["lines", "carrier", "lines[7].quantity"]) assert.equal(onPage(other, places), other);
});

test("what is no number is refused by the shop, and never sent as another one", () => {
  for (const wrong of ["two", "1.5", "-2", "1e3", "2 3", "99999999999"]) assert.equal(toLines(draft(wrong)).lines[0]?.quantity, -1, wrong);
});
