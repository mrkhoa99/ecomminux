/** What the server of the agents sends, one line for each event. */
import type { components } from "@ecomminux/admin";

export type Sum = components["schemas"]["SalesSum"];
export interface SumsCard {
  kind: "sums";
  as: "numbers" | "bars" | "table";
  title: string;
  from: string;
  until: string;
  by: string[];
  lines: Sum[];
}
export interface OrdersCard {
  kind: "orders";
  title: string;
  orders: { id: string; number: string; state: string; total: { amount: string; currency: string }; created_at: string; time_zone: string }[];
}
export type Card = SumsCard | OrdersCard;
export type Event = { conversation: string } | { text: string } | { doing: string } | { card: Card } | { error: string } | { done: true };

/** An event can come in several parts, and several can come at once. */
export async function* events(body: ReadableStream<Uint8Array>): AsyncGenerator<Event> {
  const reader = body.pipeThrough(new TextDecoderStream() as unknown as ReadableWritablePair<string, Uint8Array>).getReader();
  let rest = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    rest += value;
    const parts = rest.split("\n\n");
    rest = parts.pop() ?? "";
    for (const part of parts) yield JSON.parse(part.replace(/^data: /, "")) as Event;
  }
}

/** All days, weeks or months from the first to the last, also those without orders. */
export function allTimes(by: string, from: string, until: string): string[] {
  const times: string[] = [];
  const day = new Date(`${from}T00:00:00Z`);
  if (by === "week") day.setUTCDate(day.getUTCDate() - ((day.getUTCDay() + 6) % 7));
  if (by === "month") day.setUTCDate(1);
  for (let text = day.toISOString().slice(0, 10); text <= until; text = day.toISOString().slice(0, 10)) {
    times.push(by === "month" ? text.slice(0, 7) : text);
    if (by === "month") day.setUTCMonth(day.getUTCMonth() + 1);
    else day.setUTCDate(day.getUTCDate() + (by === "week" ? 7 : 1));
  }
  return times;
}
