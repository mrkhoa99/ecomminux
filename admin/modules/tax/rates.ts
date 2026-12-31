/** What the shop knows about tax rates, and what staff write. */
import type { paths } from "@ecomminux/admin";

export type Country = paths["/v1/admin/tax/countries"]["get"]["responses"][200]["content"]["application/json"]["items"][number];
type Rate = Country["rates"][number];

/** The one for all goods without a class. Each country needs it. */
export const standard = "standard";

/** The rate of each class that counts now, and those that begin later. */
export function byTime(rates: readonly Rate[], now: number) {
  const start = (rate: Rate) => (rate.starts_at ? Date.parse(rate.starts_at) : -Infinity);
  const later = rates.filter((one) => start(one) > now);
  const current = new Map<string, Rate>();
  for (const one of rates) {
    const other = current.get(one.class);
    if (start(one) <= now && (!other || start(other) < start(one))) current.set(one.class, one);
  }
  return { now: [...current.values()], later };
}

export interface Line {
  class: string;
  percent: string;
  /** As the browser writes it, in the time zone of the computer. Empty if it always counts. */
  starts_at: string;
  /** What the shop has given. The field has no seconds, so the original is sent as long as nobody changes it. */
  read?: string;
}

const two = (number: number) => String(number).padStart(2, "0");
export function toField(time: string): string {
  const at = new Date(time);
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}T${two(at.getHours())}:${two(at.getMinutes())}`;
}

export const newLine = (name = ""): Line => ({ class: name, percent: "", starts_at: "" });

export const begin = (country: Country | null) => ({
  rates:
    country?.rates.map(
      (one): Line => ({ class: one.class, percent: one.percent, starts_at: one.starts_at ? toField(one.starts_at) : "", ...(one.starts_at ? { read: one.starts_at } : {}) }),
    ) ?? [newLine(standard)],
});

export const toRates = (lines: readonly Line[]) =>
  lines.map((one) => {
    const start = one.read && toField(one.read) === one.starts_at ? one.read : one.starts_at && new Date(one.starts_at).toISOString();
    return { class: one.class.trim(), percent: one.percent.trim(), ...(start ? { starts_at: start } : {}) };
  });
