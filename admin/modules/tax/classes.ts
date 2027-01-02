/** What the shop knows about tax classes. A class is there if a country has a rate for it. */
import { byTime, type Country, standard } from "./rates.ts";

/** Those that staff can choose. The one that a product has can stay, also if it has gone from all countries. */
export function choices(countries: readonly Country[], own: string): string[] {
  const others = new Set([...countries.flatMap((one) => one.rates.map((rate) => rate.class)), own]);
  others.delete(standard);
  return [standard, ...[...others].sort()];
}

/** The countries that take the standard rate for this class now, because they have none of its own. */
export const without = (countries: readonly Country[], name: string, now: number): string[] =>
  countries.filter((one) => !byTime(one.rates, now).now.some((rate) => rate.class === name || name === standard)).map((one) => one.country);
