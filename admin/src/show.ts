/** How the admin shows times and money. Every page uses these two functions. */
import { region as own } from "./texts/index.ts";

/** Without a time zone, it is the one of the computer. The times of an order need the time zone of the order. */
export function showTime(time: string, zone?: string, region = own): string {
  const options: Intl.DateTimeFormatOptions = { dateStyle: "medium", timeStyle: "short" };
  if (zone) options.timeZone = zone;
  return new Intl.DateTimeFormat(region, options).format(new Date(time));
}

/** The amount stays text, because a number would lose digits of large amounts. */
export function showMoney(money: { amount: string; currency: string }, region = own): string {
  const { amount, currency } = money;
  const format = new Intl.NumberFormat(region, { style: "currency", currency });
  return format.format(amount as Intl.StringNumericLiteral);
}
