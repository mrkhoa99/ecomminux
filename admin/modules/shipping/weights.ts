/** What staff write about weights, and the request for it. */

/** A line of the page, as it was read. */
export interface Before {
  variant: string;
  /** Nothing if nobody has set the weight. */
  grams?: number | undefined;
}
export const begin = (before: readonly Before[]) => ({ grams: before.map(({ grams }) => (grams === undefined ? "" : String(grams))) });

const MOST_GRAMS = 1_000_000_000;

/** An empty field takes the weight away. What is no weight becomes 0, which the shop refuses, so that a mistake never takes one away. */
function toGrams(text: string): number | null {
  if (!text) return null;
  const grams = /^\d+$/.test(text) ? Number(text) : 0;
  return grams <= MOST_GRAMS ? grams : 0;
}

/** Only what is different from before, and for each one its line on the page. */
export function toWeights(before: readonly Before[], written: readonly string[]) {
  const start = begin(before).grams;
  const changed = before.flatMap(({ variant }, place) => {
    const text = (written[place] ?? "").trim();
    return text === start[place] ? [] : [{ place, line: { variant, grams: toGrams(text) } }];
  });
  return { weights: changed.map((one) => one.line), places: changed.map((one) => one.place) };
}

/** How many variants would lose their weight. */
export const removed = (before: readonly Before[], written: readonly string[]) => before.filter((one, place) => one.grams !== undefined && !written[place]?.trim()).length;

/** The shop names a line of the request. This is the same one on the page. */
export function onPage(field: string, places: readonly number[]): string {
  const place = places[Number(/^weights\[(\d+)\]/.exec(field)?.[1] ?? -1)];
  return place === undefined ? field : `grams[${place}]`;
}
