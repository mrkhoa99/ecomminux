/** What staff write on the page, and the request for it. */
export interface Draft {
  lines: { variant: string; quantity: string }[];
  carrier: string;
  tracking: string;
}

/** The lines of the parcel, and for each one its line on the page. Whatever stays at the location is left out. */
export function toLines(draft: Draft): { lines: { variant: string; quantity: number }[]; places: number[] } {
  const wanted = draft.lines.flatMap(({ variant, quantity }, place) => {
    const text = quantity.trim();
    if (text === "" || /^0+$/.test(text)) return [];
    // The shop refuses everything below one, and says why at this line.
    return [{ place, line: { variant, quantity: /^\d{1,9}$/.test(text) ? Number(text) : -1 } }];
  });
  return { lines: wanted.map((one) => one.line), places: wanted.map((one) => one.place) };
}

/** The shop names a line of the request. This is the same one on the page. */
export function onPage(field: string, places: readonly number[]): string {
  const [, line = "", rest = ""] = /^lines\[(\d+)\]\.(.+)$/.exec(field) ?? [];
  const place = places[Number(line)];
  // A problem of the variant is shown at the only field of this line.
  return rest && place !== undefined ? `lines[${place}].quantity` : field;
}
