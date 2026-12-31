/** The days for one click. An order has the day of its shop, so "today" is the one of the shop too, and not of the computer. */
const text = (day: Date) => day.toISOString().slice(0, 10);

export type Span = "today" | "week" | "month";

export const todayIn = (timeZone: string | undefined, now = new Date()) => new Intl.DateTimeFormat("en-CA", { timeZone, dateStyle: "short" }).format(now);

export function daysOf(span: Span, today: string): { from: string; until: string } {
  const first = new Date(`${today}T00:00:00Z`);
  // Sunday is 0, and a week begins on Monday.
  if (span === "week") first.setUTCDate(first.getUTCDate() - ((first.getUTCDay() + 6) % 7));
  if (span === "month") first.setUTCDate(1);
  return { from: text(first), until: today };
}
