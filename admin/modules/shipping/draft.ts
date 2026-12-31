/** What staff write about a shipping method, and the request for it. */
import type { paths } from "@ecomminux/admin";

export type Method = paths["/v1/admin/shipping/methods/{id}"]["get"]["responses"][200]["content"]["application/json"];

export interface Price {
  /** In grams. Empty for any weight. */
  up_to: string;
  price: string;
}
export interface Draft {
  code: string;
  name: string;
  active: boolean;
  countries: string[];
  only_postcodes: string;
  not_postcodes: string;
  free_from: string;
  rates: Price[];
}

export const newPrice = (): Price => ({ up_to: "", price: "" });

export const begin = (method?: Method): Draft => ({
  code: method?.code ?? "",
  name: method?.name ?? "",
  active: method?.active ?? true,
  countries: method?.countries ?? [],
  only_postcodes: method?.only_postcodes.join(", ") ?? "",
  not_postcodes: method?.not_postcodes.join(", ") ?? "",
  free_from: method?.free_from?.amount ?? "",
  rates: method?.rates.map(({ up_to, price }) => ({ up_to: up_to === null ? "" : String(up_to), price: price.amount })) ?? [newPrice()],
});

/** A postcode can have a space inside, so only commas are between them. */
const parts = (text: string) => text.split(/[,;\n]/).map((one) => one.trim()).filter(Boolean);

/** Nothing means any weight. What is no number becomes 0, which the shop refuses, so that it never counts as any weight. */
const grams = (text: string) => (text.trim() ? { up_to: /^\d+$/.test(text.trim()) ? Number(text) : 0 } : {});

export function toBody({ code: _, free_from, only_postcodes, not_postcodes, rates, ...others }: Draft, currency: string) {
  const money = (amount: string) => ({ amount: amount.trim(), currency });
  return {
    ...others,
    only_postcodes: parts(only_postcodes),
    not_postcodes: parts(not_postcodes),
    ...(free_from.trim() ? { free_from: money(free_from) } : {}),
    rates: rates.map((one) => ({ ...grams(one.up_to), price: money(one.price) })),
  };
}

/** The shop names one entry of a list, such as `not_postcodes[1]`. The page has one field for all of them. */
export function onPage<One extends { field: string; message: string }>(problems: readonly One[], { countries, only_postcodes, not_postcodes }: Draft): One[] {
  const lists: Record<string, readonly string[]> = { countries, only_postcodes: parts(only_postcodes), not_postcodes: parts(not_postcodes) };
  return problems.map((one) => {
    const [, name = "", place = ""] = /^(\w+)\[(\d+)\]$/.exec(one.field) ?? [];
    const entry = lists[name]?.[Number(place)];
    return entry === undefined ? one : { ...one, field: name, message: `${entry}: ${one.message}` };
  });
}
