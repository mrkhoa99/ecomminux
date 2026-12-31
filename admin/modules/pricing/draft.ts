/** What staff write, and the request for it. */

/** A line of the page, as it was read. */
export interface Before {
  variant: string;
  /** Nothing if there is no price in this market. */
  price?: { amount: string; version: string } | undefined;
}
export const begin = (before: readonly Before[]) => ({ amounts: before.map(({ price }) => price?.amount ?? "") });

const isSame = (text: string, { price }: Before) => text.trim() === (price?.amount ?? "");

/**
 * Only what is different from before, and for each one its line on the page. An empty field removes the price. An amount stays the text that
 * was written, because the shop decides what is a price, and a number would lose digits.
 */
export function toPrices(before: readonly Before[], amounts: readonly string[], currency: string) {
  const changed = before.flatMap((one, place) => {
    const text = amounts[place] ?? "";
    if (isSame(text, one)) return [];
    const price = text.trim() ? { amount: text.trim(), currency } : null;
    return [{ place, line: { variant: one.variant, price, ...(one.price ? { version: one.price.version } : {}) } }];
  });
  return { prices: changed.map((one) => one.line), places: changed.map((one) => one.place) };
}

/** How many variants would lose their price. */
export const removed = (before: readonly Before[], amounts: readonly string[]) => before.filter((one, place) => one.price && !amounts[place]?.trim()).length;

/** The shop names a line of the request. This is the same one on the page. */
export function onPage(field: string, places: readonly number[]): string {
  const place = places[Number(/^prices\[(\d+)\]/.exec(field)?.[1] ?? -1)];
  return place === undefined ? field : `amounts[${place}]`;
}
