/** What staff write about a market, and the request for it. */
import type { Market } from "../index.ts";

export interface Draft {
  code: string;
  name: string;
  currency: string;
  countries: string;
  rest: boolean;
  offers_all: boolean;
  time_zone: string;
}

export const begin = (market: Market | undefined, zone: string): Draft => ({
  code: market?.code ?? "",
  name: market?.name ?? "",
  currency: market?.currency ?? "",
  countries: market?.countries.join(", ") ?? "",
  rest: market?.rest ?? false,
  offers_all: market?.offers_all ?? true,
  time_zone: market?.time_zone ?? zone,
});

/** "de, FR" is DE and FR. The shop decides if there are such countries. */
export const codes = (text: string) => text.toUpperCase().split(/[\s,;]+/).filter(Boolean);

/** A market for all other countries has no list of its own. */
export const toBody = ({ countries, rest, currency, code: _, ...others }: Draft) => ({
  ...others,
  rest,
  currency: currency.trim().toUpperCase(),
  countries: rest ? [] : codes(countries),
});

/** Only what is different, so that nothing else is changed back. */
export function changes(before: Draft, after: Draft): Partial<ReturnType<typeof toBody>> {
  const old: Record<string, unknown> = toBody(before);
  return Object.fromEntries(Object.entries(toBody(after)).filter(([name, value]) => JSON.stringify(value) !== JSON.stringify(old[name])));
}

/**
 * The version to send. A newer one is right if the settings are still those that somebody has read, such as after the market was opened
 * on the same page. Otherwise it is the old one, and the shop refuses it.
 */
export function versionFor(read: Market, now: Market | undefined): string {
  const settings = (market: Market) => JSON.stringify(begin(market, ""));
  return now && settings(now) === settings(read) ? now.version : read.version;
}

interface Problem {
  field: string;
  code: string;
  message: string;
}

/** The shop names one country of the list. The page has one field for all, so the code goes into the message. */
export function onPage<One extends Problem>(problems: readonly One[], sent: readonly string[]): One[] {
  const place = (one: One) => /^countries\[(\d+)\]$/.exec(one.field)?.[1];
  const [first] = problems.filter(place);
  const others = problems.filter((one) => !place(one));
  if (!first) return others;
  const message = problems.filter(place).map((one) => `${sent[Number(place(one))]}: ${one.message}`).join(". ");
  return [...others, { ...first, field: "countries", message }];
}
