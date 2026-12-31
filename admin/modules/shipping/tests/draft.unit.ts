import assert from "node:assert/strict";
import { test } from "node:test";
import { begin, onPage, toBody } from "../draft.ts";

const draft = { ...begin(), name: "Standard", code: "standard" };

test("only an empty weight means any weight", () => {
  const upTo = (up_to: string) => toBody({ ...draft, rates: [{ up_to, price: " 4.90 " }] }, "EUR").rates[0];
  assert.deepEqual(upTo(" "), { price: { amount: "4.90", currency: "EUR" } });
  assert.equal(upTo("1000")?.up_to, 1000);
  // The shop refuses 0.
  for (const text of ["1 kg", "1,000", "-5", "1.5"]) assert.equal(upTo(text)?.up_to, 0);
});

test("postcodes keep their spaces, and nothing is sent for empty fields", () => {
  const body = toBody({ ...draft, only_postcodes: "SW1A 1, 20;97", countries: ["FR"] }, "EUR");
  assert.deepEqual([body.only_postcodes, body.not_postcodes, body.countries], [["SW1A 1", "20", "97"], [], ["FR"]]);
  assert.ok(!("free_from" in body) && !("code" in body));
});

test("a method is sent back as it was read", () => {
  const eur = (amount: string) => ({ amount, currency: "EUR" });
  const terms = {
    name: "Corsica", active: false, countries: ["FR"], only_postcodes: ["20"], not_postcodes: ["2099"], free_from: eur("50.00"),
  };
  const read = { ...terms, id: "1", version: "2", market: "2", code: "corsica", rates: [{ up_to: 1000, price: eur("4.90") }, { up_to: null, price: eur("7.90") }] };
  assert.deepEqual(toBody(begin(read), "EUR"), { ...terms, rates: [{ up_to: 1000, price: eur("4.90") }, { price: eur("7.90") }] });
});

test("a problem with one entry of a list comes to its field", () => {
  const problems = [{ field: "not_postcodes[1]", message: "Enter letters" }, { field: "rates[0].price", message: "Too small" }];
  assert.deepEqual(onPage(problems, { ...draft, not_postcodes: "20, ??" }), [{ field: "not_postcodes", message: "??: Enter letters" }, problems[1]]);
});
