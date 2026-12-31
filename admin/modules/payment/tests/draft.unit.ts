import assert from "node:assert/strict";
import { test } from "node:test";
import { newLine, toMethods } from "../draft.ts";

const line = { provider: "bank_transfer", name: "Transfer", instructions: "", days: "" };

test("empty fields are not sent, and a wrong number of days is refused", () => {
  assert.deepEqual(toMethods([line]), [{ provider: "bank_transfer", name: "Transfer" }]);
  assert.deepEqual(toMethods([{ ...line, instructions: "IBAN", days: "10" }]), [{ provider: "bank_transfer", name: "Transfer", instructions: "IBAN", days: 10 }]);
  for (const days of ["ten", "1.5", "99999999999"]) assert.equal(toMethods([{ ...line, days }])[0]?.days, 0);
});

test("a new line has a provider that is still free", () => {
  const providers = ["bank_transfer", "test"].map((provider) => ({ provider, description: provider, test: false }));
  assert.equal(newLine(providers, [line])?.provider, "test");
  assert.equal(newLine(providers, [line, { ...line, provider: "test" }]), undefined);
});
