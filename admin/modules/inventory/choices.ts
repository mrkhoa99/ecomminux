/** The first, second and further choice of a market, as fields on a page. An empty one is no choice. */

/** One more field than there are choices, as long as there is a location left for it. */
export function fields(chosen: readonly string[], all: number): string[] {
  const named = chosen.filter(Boolean);
  return named.length < Math.min(all, 100) ? [...named, ""] : named;
}

/** The request, and the field on the page of each location in it. */
export function toLocations(chosen: readonly string[]) {
  const named = chosen.flatMap((id, place) => (id ? [{ id, place }] : []));
  return { locations: named.map((one) => one.id), places: named.map((one) => one.place) };
}

/** The shop counts without the empty ones. */
export function onPage(field: string, places: readonly number[]): string {
  const place = places[Number(/^locations\[(\d+)\]$/.exec(field)?.[1] ?? -1)];
  return place === undefined ? field : `locations[${place}]`;
}
