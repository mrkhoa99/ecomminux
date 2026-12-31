/** What staff write, and the requests for it. */
import type { components } from "@ecomminux/admin";

type Reason = components["schemas"]["InventoryStockReasonInput"];
const HIGHEST = 1_000_000_000;

/** What has happened, and if it adds pieces. So nobody has to type a sign. */
export const events = {
  received: { reason: "received", adds: true },
  returned: { reason: "returned", adds: true },
  damaged: { reason: "damaged", adds: false },
  lost: { reason: "lost", adds: false },
  other_more: { reason: "other", adds: true },
  other_less: { reason: "other", adds: false },
} as const satisfies Record<string, { reason: Reason; adds: boolean }>;
export type Happened = keyof typeof events;

/** `wrong` for what is no number. The shop refuses it, and says why. */
function toNumber(text: string, wrong: number): number {
  const number = /^\d+$/.test(text.trim()) ? Number(text) : wrong;
  return number <= HIGHEST ? number : wrong;
}
const noted = (note: string) => (note.trim() ? { note } : {});

export interface Correction {
  happened: Happened;
  pieces: string;
  note: string;
}
export function toCorrection(variant: string, { happened, pieces, note }: Correction) {
  const { reason, adds } = events[happened];
  const number = toNumber(pieces, 0);
  return { changes: [{ variant, change: adds || number === 0 ? number : -number }], reason, ...noted(note) };
}

export interface Counted {
  quantities: string[];
  note: string;
}
/** A line of the page for counting, as it was read. */
export interface Before {
  variant: string;
  /** Nothing if nobody has counted it here. */
  level?: { quantity: number; version: string } | undefined;
}
export const begin = (before: readonly Before[]): Counted => ({ quantities: before.map(({ level }) => (level ? String(level.quantity) : "")), note: "" });

/** Only what is different from before, and for each one its line on the page. An empty field was not counted. */
export function toCount(before: readonly Before[], { quantities, note }: Counted) {
  const counted = before.flatMap(({ variant, level }, place) => {
    const text = quantities[place]?.trim() ?? "";
    if (text === "" || text === String(level?.quantity ?? "")) return [];
    return [{ place, line: { variant, quantity: toNumber(text, -1), ...(level ? { version: level.version } : {}) } }];
  });
  return { body: { levels: counted.map((one) => one.line), ...noted(note) }, places: counted.map((one) => one.place) };
}

/** The shop names a line of the request. This is the same one on the page. */
export function onPage(field: string, places: readonly number[]): string {
  const place = places[Number(/^levels\[(\d+)\]\./.exec(field)?.[1] ?? -1)];
  return place === undefined ? field : `quantities[${place}]`;
}
