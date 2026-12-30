import assert from "node:assert/strict";
import { test } from "node:test";
import type { Product } from "../../modules/catalog/admin/index.ts";
import { combine, draftOf, emptyDraft, missingFor, newOption, onPage, settle, toCreate, toPatch } from "../../modules/catalog/admin/product/draft.ts";

const attributes = [
  { code: "material", kind: "text", owner: "product", name: "Material", required: true },
  { code: "washable", kind: "yes_no", owner: "product", name: "Washable", required: false },
  { code: "seasons", kind: "choices", owner: "product", name: "Seasons", required: false },
  { code: "weight", kind: { number: null } as never, owner: "variant", name: "Weight", required: true },
] as never as Parameters<typeof missingFor>[1] & Parameters<typeof emptyDraft>[0];

const shirt = {
  id: "9",
  version: "3",
  state: "draft",
  type: null,
  name: "Shirt",
  description: "",
  attributes: { washable: true, seasons: ["summer"] },
  options: [{ id: "1", name: "Size", values: [{ id: "11", value: "S" }, { id: "12", value: "M" }] }],
  variants: [
    { id: "21", sku: "TS-S", barcode: null, delivery: "shipped", archived: false, for_sale: false, values: { Size: "S" }, attributes: { weight: "0.2" }, images: [] },
    { id: "22", sku: "TS-M", barcode: "1", delivery: "shipped", archived: false, for_sale: false, values: { Size: "M" }, attributes: {}, images: [] },
  ],
  images: { items: [], version: "3" },
  keys: {},
} satisfies Product as Product;

const start = draftOf(shirt, attributes);

test("without a change, nothing is sent", () => {
  assert.deepEqual(toPatch(start, structuredClone(start), attributes).body, {});
});

test("only what changed is sent", () => {
  const draft = structuredClone(start);
  draft.name = "T-shirt";
  draft.attributes = { material: "Cotton", washable: "", seasons: [] };
  draft.variants[1]!.barcode = "";
  draft.variants[1]!.attributes["weight"] = "0.3";
  const { body, lines } = toPatch(start, draft, attributes);
  assert.deepEqual(body, {
    name: "T-shirt",
    attributes: { material: "Cotton", washable: null, seasons: null },
    variants: [{ id: "22", barcode: "", attributes: { weight: "0.3" } }],
  });
  assert.deepEqual(lines, [1]);
});

test("a new size, with its variant", () => {
  const draft = structuredClone(start);
  draft.options[0]!.more = "L, m , l,";
  const next = combine(draft, attributes, "ts")!;
  assert.equal(next.variants.length, 3);
  const { body } = toPatch(start, next, attributes);
  assert.deepEqual(body, {
    options: [{ id: "1", name: "Size", values: [{ id: "11", value: "S" }, { id: "12", value: "M" }, { value: "L" }] }],
    variants: [{ sku: "TS-L", values: { Size: "L" } }],
  });
});

test("a removed option takes its values from the variants", () => {
  const draft = structuredClone(start);
  draft.options = [];
  draft.variants[1]!.archived = true;
  const { body } = toPatch(start, draft, attributes);
  assert.deepEqual(body, {
    options: [],
    variants: [
      { id: "21", values: { Size: null } },
      { id: "22", archived: true, values: { Size: null } },
    ],
  });
});

test("a renamed value changes no variant", () => {
  const draft = structuredClone(start);
  draft.options[0]!.values[0]!.value = "Small";
  assert.deepEqual(Object.keys(toPatch(start, draft, attributes).body), ["options"]);
});

test("a new product with all combinations", () => {
  const draft = { ...emptyDraft(attributes), name: "Shirt" };
  draft.options = [{ ...newOption("Size"), more: "S, M, L" }, newOption("Colour", ["Dark blue", "Red"])];
  const next = combine(draft, attributes, "TS")!;
  assert.deepEqual(next.variants.map((one) => one.sku), ["TS-S-DARK-BLUE", "TS-S-RED", "TS-M-DARK-BLUE", "TS-M-RED", "TS-L-DARK-BLUE", "TS-L-RED"]);
  // Again changes nothing, and a removed one comes back.
  assert.equal(combine(next, attributes, "TS")!.variants.length, 6);
  assert.equal(combine({ ...next, variants: next.variants.slice(1) }, attributes, "TS")!.variants.length, 6);
  const { body } = toCreate(next, attributes);
  assert.deepEqual(body.options?.[0], { name: "Size", values: ["S", "M", "L"] });
  assert.deepEqual(body.variants[1], { sku: "TS-S-RED", values: { Size: "S", Colour: "Red" }, attributes: {} });
  assert.deepEqual(body.attributes, {});
});

test("not more than 1,000 variants", () => {
  const draft = emptyDraft(attributes);
  const numbers = (count: number) => Array.from({ length: count }, (_, n) => String(n));
  draft.options = [newOption("A", numbers(25)), newOption("B", numbers(40))];
  assert.equal(combine(draft, attributes, "")!.variants.length, 1000);
  draft.options = [newOption("A", numbers(1001))];
  assert.equal(combine(draft, attributes, ""), undefined);
  draft.options = Array.from({ length: 8 }, (_, n) => newOption(`O${n}`, numbers(200)));
  assert.equal(combine(draft, attributes, ""), undefined);
});

test("a problem of the API is found on the page", () => {
  const options = settle(start.options);
  const about = { lines: [4, 7], options };
  assert.equal(onPage("variants[1].sku", about), "variants[7].sku");
  assert.equal(onPage("variants[0].values.Size", about), "variants[4].choices.i1");
  assert.equal(onPage("variants[1].attributes.weight", about), "variants[7].attributes.weight");
  assert.equal(onPage("options[0].values[2]", about), "options[0].values[2].value");
  assert.equal(onPage("attributes.material", about), "attributes.material");
});

test("what a product needs before it can be sold", () => {
  assert.deepEqual(missingFor(shirt, attributes, undefined), {
    hasVariant: true,
    attributes: [
      { name: "Material", variants: undefined, isMissing: true },
      { name: "Weight", variants: 1, isMissing: true },
    ],
  });
  assert.deepEqual(missingFor(shirt, attributes, ["washable"]).attributes, []);
});
