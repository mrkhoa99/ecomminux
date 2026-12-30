/** What staff write on the page of a product, and what of it goes to the shop. Without React, so that it can be tested alone. */
import type { components, paths } from "@ecomminux/admin";
import type { Product } from "../index.ts";

type Attribute = components["schemas"]["CatalogAttribute"];
type Owned = Pick<Attribute, "code" | "kind" | "owner">;
type ApiValue = components["schemas"]["CatalogAttributeValue"];
type Changes = Omit<paths["/v1/admin/catalog/products/{id}"]["patch"]["requestBody"]["content"]["application/json"], "version">;
type NewProduct = paths["/v1/admin/catalog/products"]["post"]["requestBody"]["content"]["application/json"];

/** A text, or the codes of several choices. Yes and no are texts too, because a field can be empty. */
export type Written = string | string[];

export interface OptionDraft {
  /** The ID, or one that counts only on this page. */
  key: string;
  isNew: boolean;
  name: string;
  values: { key: string; isNew: boolean; value: string }[];
  /** More values, with commas. */
  more: string;
}
export interface VariantDraft {
  key: string;
  isNew: boolean;
  sku: string;
  barcode: string;
  delivery: string;
  archived: boolean;
  /** For the key of each option the key of the value. */
  choices: Record<string, string>;
  attributes: Record<string, Written>;
}
export interface Draft {
  name: string;
  description: string;
  type: string;
  attributes: Record<string, Written>;
  options: OptionDraft[];
  variants: VariantDraft[];
}

export const MOST_VARIANTS = 1000;
/** Begins with a letter, because the form takes a number for the place in a list. */
const newKey = () => `n${crypto.randomUUID()}`;
const keyOf = (id: string) => `i${id}`;
const idOf = (key: string) => key.slice(1);

const write = (value: ApiValue | undefined, kind: Owned["kind"]): Written => {
  if (Array.isArray(value)) return value;
  if (value === undefined) return kind === "choices" ? [] : "";
  return typeof value === "boolean" ? (value ? "yes" : "no") : value;
};
function writeAll(values: Record<string, ApiValue>, attributes: readonly Owned[], owner: Owned["owner"]) {
  const own = attributes.filter((one) => one.owner === owner);
  return Object.fromEntries(own.map(({ code, kind }) => [code, write(values[code], kind)]));
}

export function newVariant(attributes: readonly Owned[], choices: Record<string, string> = {}, sku = ""): VariantDraft {
  const values = writeAll({}, attributes, "variant");
  return { key: newKey(), isNew: true, sku, barcode: "", delivery: "", archived: false, choices, attributes: values };
}
export const newOption = (name = "", values: readonly string[] = []): OptionDraft => ({
  key: newKey(),
  isNew: true,
  name,
  values: values.map((value) => ({ key: newKey(), isNew: true, value })),
  more: "",
});
export const emptyDraft = (attributes: readonly Owned[]): Draft => ({
  name: "",
  description: "",
  type: "",
  attributes: writeAll({}, attributes, "product"),
  options: [],
  variants: [newVariant(attributes)],
});

export function draftOf(product: Product, attributes: readonly Owned[]): Draft {
  const options = product.options.map(({ id, name, values }) => ({
    key: keyOf(id),
    isNew: false,
    name,
    values: values.map((one) => ({ key: keyOf(one.id), isNew: false, value: one.value })),
    more: "",
  }));
  const variants = product.variants.map((variant) => {
    const chosen = options.flatMap((option) => {
      const value = option.values.find((one) => one.value === variant.values[option.name]);
      return value ? [[option.key, value.key]] : [];
    });
    return {
      key: keyOf(variant.id),
      isNew: false,
      sku: variant.sku,
      barcode: variant.barcode ?? "",
      delivery: variant.delivery,
      archived: variant.archived,
      choices: Object.fromEntries(chosen),
      attributes: writeAll(variant.attributes, attributes, "variant"),
    };
  });
  const values = writeAll(product.attributes, attributes, "product");
  return { name: product.name, description: product.description, type: product.type ?? "", attributes: values, options, variants };
}

/** The texts with commas become values. What the option has already is left out. */
export function settle(options: readonly OptionDraft[]): OptionDraft[] {
  return options.map((option) => {
    const known = new Set(option.values.map((one) => one.value.trim().toLowerCase()));
    const added = option.more.split(",").map((one) => one.trim()).filter((one) => {
      const isNew = one !== "" && !known.has(one.toLowerCase());
      known.add(one.toLowerCase());
      return isNew;
    });
    return { ...option, values: [...option.values, ...newOption("", added).values], more: "" };
  });
}

const partOfSku = (text: string) => text.trim().toUpperCase().replace(/\s+/g, "-");

/** Adds a variant for each combination that is not there, or gives nothing if there would be too many. */
export function combine(draft: Draft, attributes: readonly Owned[], begin: string): Draft | undefined {
  // Once, because new values get their keys here.
  const settled = settle(draft.options);
  const options = settled.filter((option) => option.values.length > 0);
  // The empty line of a new product, and lines from before an option was added.
  const isComplete = (variant: VariantDraft) => options.every((option) => variant.choices[option.key]);
  const kept = draft.variants.filter((variant) => !variant.isNew || variant.sku !== "" || isComplete(variant));
  const count = options.reduce((all, option) => all * option.values.length, 1);
  if (count > MOST_VARIANTS) return undefined;
  let all: { choices: Record<string, string>; names: string[] }[] = [{ choices: {}, names: begin.trim() ? [begin] : [] }];
  for (const { key, values } of options) {
    all = all.flatMap((one) =>
      values.map((value) => ({ choices: { ...one.choices, [key]: value.key }, names: [...one.names, value.value] })),
    );
  }
  const sign = (choices: Record<string, string>) => options.map(({ key }) => choices[key]).join(" ");
  const there = new Set(kept.map((variant) => sign(variant.choices)));
  const added = all
    .filter(({ choices }) => !there.has(sign(choices)))
    .map(({ choices, names }) => newVariant(attributes, choices, begin.trim() ? names.map(partOfSku).join("-") : ""));
  const variants = [...kept, ...added];
  if (variants.length > MOST_VARIANTS) return undefined;
  return { ...draft, options: settled, variants };
}

/** What the form has, as the API wants it. `null` takes a value away. */
function read(value: Written, kind: Owned["kind"] | undefined): ApiValue | null {
  if (Array.isArray(value)) return value.length > 0 ? value : null;
  const text = value.trim();
  if (text === "") return null;
  return kind === "yes_no" ? text === "yes" : text;
}
function changedValues(before: Record<string, Written>, after: Record<string, Written>, attributes: readonly Owned[]) {
  const changed = Object.entries(after).filter(([code, value]) => JSON.stringify(before[code] ?? "") !== JSON.stringify(value));
  // An attribute that was never there needs no `null`.
  const isNeeded = ([code, value]: [string, Written]) => before[code] !== undefined || read(value, "text") !== null;
  const kinds = new Map(attributes.map(({ code, kind }) => [code, kind]));
  return Object.fromEntries(changed.filter(isNeeded).map(([code, value]) => [code, read(value, kinds.get(code))]));
}
const isEmpty = (object: object) => Object.keys(object).length === 0;

export interface Request<Body> {
  body: Body;
  /** For each variant in the request its line on the page. */
  lines: number[];
  /** The options of the page, as they were sent. */
  options: OptionDraft[];
}

function chosenNames(options: readonly OptionDraft[], choices: Record<string, string>) {
  return options.flatMap((option) => {
    const value = option.values.find((one) => one.key === choices[option.key]);
    return value ? [[option.name, value.value] as const] : [];
  });
}

export function toCreate(draft: Draft, attributes: readonly Owned[]): Request<NewProduct> {
  const options = settle(draft.options);
  const nothing = emptyDraft(attributes).attributes;
  const own = newVariant(attributes).attributes;
  const variants = draft.variants.map((variant) => ({
    sku: variant.sku,
    values: Object.fromEntries(chosenNames(options, variant.choices)),
    attributes: changedValues(own, variant.attributes, attributes),
    ...(variant.barcode ? { barcode: variant.barcode } : {}),
    ...(variant.delivery ? { delivery: variant.delivery } : {}),
  }));
  const body = {
    name: draft.name,
    description: draft.description,
    ...(draft.type ? { type: draft.type } : {}),
    attributes: changedValues(nothing, draft.attributes, attributes),
    options: options.map(({ name, values }) => ({ name, values: values.map(({ value }) => value) })),
    variants,
  };
  return { body: body as NewProduct, lines: draft.variants.map((_, line) => line), options };
}

/** Only what has changed. */
export function toPatch(before: Draft, after: Draft, attributes: readonly Owned[]): Request<Changes> {
  const options = settle(after.options);
  const removed = before.options.filter((old) => !options.some((option) => option.key === old.key));
  const old = new Map(before.variants.map((variant) => [variant.key, variant]));
  const lines: number[] = [];
  const variants = after.variants.flatMap((variant, line) => {
    const was = old.get(variant.key);
    const values = Object.fromEntries([
      ...removed.filter((option) => was?.choices[option.key]).map((option) => [option.name, null] as const),
      ...chosenNames(options.filter((option) => was?.choices[option.key] !== variant.choices[option.key]), variant.choices),
    ]);
    const own = changedValues(was?.attributes ?? newVariant(attributes).attributes, variant.attributes, attributes);
    const change = {
      ...(variant.sku !== was?.sku ? { sku: variant.sku } : {}),
      ...(variant.barcode !== (was?.barcode ?? "") ? { barcode: variant.barcode } : {}),
      ...(variant.delivery !== (was?.delivery ?? "") ? { delivery: variant.delivery } : {}),
      ...(variant.archived !== (was?.archived ?? false) ? { archived: variant.archived } : {}),
      ...(isEmpty(values) ? {} : { values }),
      ...(isEmpty(own) ? {} : { attributes: own }),
    };
    if (was && isEmpty(change)) return [];
    lines.push(line);
    return [was ? { id: idOf(variant.key), ...change } : change];
  });
  const values = changedValues(before.attributes, after.attributes, attributes);
  const sent = ({ key, isNew, name, values }: OptionDraft) => ({
    ...(isNew ? {} : { id: idOf(key) }),
    name,
    values: values.map((one) => ({ ...(one.isNew ? {} : { id: idOf(one.key) }), value: one.value })),
  });
  const list = options.map(sent);
  const body = {
    ...(after.name !== before.name ? { name: after.name } : {}),
    ...(after.description !== before.description ? { description: after.description } : {}),
    ...(after.type !== before.type ? { type: after.type } : {}),
    ...(isEmpty(values) ? {} : { attributes: values }),
    ...(JSON.stringify(list) !== JSON.stringify(before.options.map(sent)) ? { options: list } : {}),
    ...(variants.length > 0 ? { variants } : {}),
  };
  return { body: body as Changes, lines, options };
}

/** The API names a field of the request. This is the one on the page. */
export function onPage(field: string, { lines, options }: Pick<Request<unknown>, "lines" | "options">): string {
  const variant = field.match(/^variants\[(\d+)\](.*)$/);
  if (variant) {
    const [, place, rest = ""] = variant;
    const own = `variants[${lines[Number(place)] ?? 0}]`;
    const option = options.find(({ name }) => rest === `.values.${name}`);
    return option ? `${own}.choices.${option.key}` : own + rest;
  }
  // The API gives the text of a new value without a name for it.
  return field.replace(/^(options\[\d+\]\.values\[\d+\])$/, "$1.value");
}

type ForSale = Pick<Attribute, "code" | "name" | "owner" | "required">;

/** The required attributes without a value. `codes` are those of the type. */
export function missingFor(product: Product, attributes: readonly ForSale[], codes: readonly string[] | undefined) {
  const open = product.variants.filter((variant) => !variant.archived);
  const needed = attributes.filter((one) => one.required && (!codes || codes.includes(one.code)));
  const lacking = needed.map(({ code, name, owner }) => {
    const variants = owner === "variant" ? open.filter((variant) => !(code in variant.attributes)).length : undefined;
    return { name, variants, isMissing: owner === "variant" ? !!variants : !(code in product.attributes) };
  });
  return { hasVariant: open.length > 0, attributes: lacking.filter((one) => one.isMissing) };
}
