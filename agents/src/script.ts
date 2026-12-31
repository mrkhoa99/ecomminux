/**
 * Answers without an AI model, for a preview. The sentences are written here, but the tools are the real ones with the data of the shop.
 * `GET /agent/about` says `scripted`, and then the pages say so to everybody who looks at them.
 */
import type Anthropic from "@anthropic-ai/sdk";
import type { Model, Reply } from "./loop.ts";

interface Now {
  text: string;
  /** Such as 2026-12-31. */
  today: string;
  /** What the tools have answered to this question, in their order. */
  results: any[];
}
type Step = (now: Now) => { calls: [name: string, input: Record<string, unknown>][] } | { say: string };
export interface Scene {
  when: RegExp;
  steps: Step[];
}

const call = (name: string, input: Record<string, unknown> = {}) => ({ calls: [[name, input]] as [string, Record<string, unknown>][] });
const say = (text: string) => ({ say: text });
const shift = (day: string, days: number) => new Date(Date.parse(`${day}T00:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10);
const monday = (day: string) => shift(day, -((new Date(`${day}T00:00:00Z`).getUTCDay() + 6) % 7));
const orders = (sums: { lines: { orders: number }[] }) => {
  const count = sums.lines[0]?.orders ?? 0;
  return count === 1 ? "1 confirmed order" : `${count} confirmed orders`;
};

/** The sum, then the same orders in another way, then the best products. */
const report = (from: (today: string) => string, time: string, by: string | undefined, end: (best: string, now: Now) => string): Step[] => [
  ({ today }) => ({
    calls: [
      ["sums", { from: from(today), until: today }],
      ...(by ? [["sums", { from: from(today), until: today, by }] as [string, Record<string, unknown>]] : []),
      ["sums", { from: from(today), until: today, by: "product", limit: 5 }],
    ],
  }),
  ({ results }) => ({
    calls: [
      ["show", { result: results[0].result, as: "numbers", title: `Orders ${time}` }],
      ...(by ? [["show", { result: results[1].result, as: "bars", title: `Each ${by} ${time}` }] as [string, Record<string, unknown>]] : []),
      ["show", { result: results.at(-1).result, as: "table", title: `Best products ${time}` }],
    ],
  }),
  (now) => {
    const best = now.results[by ? 2 : 1].lines[0]?.name;
    return say(best ? end(best, now) : `There are no confirmed orders ${time} yet.`);
  },
];

export const staffScenes: Scene[] = [
  {
    when: /month/i,
    steps: report((today) => `${today.slice(0, 8)}01`, "this month", "week", (best, { results }) => `This month has ${orders(results[0])} so far. ${best} brings in the most.`),
  },
  { when: /week/i, steps: report(monday, "this week", "day", (best, { results }) => `This week has ${orders(results[0])} until today, and ${best} is in front.`) },
  { when: /today|day/i, steps: report((today) => today, "today", undefined, (best, { results }) => `So far there are ${orders(results[0])} today. The best product is ${best}.`) },
  { when: /./, steps: [() => say("This is a preview with prepared answers. Ask me about the orders of today, this week or this month.")] },
];

const countries: Record<string, string> = { france: "FR", germany: "DE", spain: "ES", italy: "IT", "united states": "US", usa: "US", vietnam: "VN" };
const words = (text: string): string[] => text.toLowerCase().match(/[\p{L}\d]+/gu) ?? [];
/** How many words of a name are in the question. */
const fit = (name: string, text: string) => {
  const wanted = new Set<string>(words(text));
  return words(name).filter((word) => wanted.has(word)).length;
};

export const shopperScenes: Scene[] = [
  {
    when: /\d{4,}/,
    steps: [
      ({ text }) => {
        const country = Object.keys(countries).find((name) => text.toLowerCase().includes(name));
        return call("set_delivery", { country: countries[country ?? ""] ?? "US", postcode: text.match(/\d{4,}/)?.[0] ?? "" });
      },
      () => call("prepare_order"),
      () => say("Here is your order. Fill in where it goes, and place it when everything is right."),
    ],
  },
  {
    when: /\b(add|take|cart|buy)\b/i,
    steps: [
      () => call("find_products"),
      ({ results, text }) => {
        const [best] = [...results[0].products].sort((one, other) => fit(other.name, text) - fit(one.name, text));
        return call("open_product", { product: best.id });
      },
      ({ results, text }) => {
        const sold = results[1].variants.filter((one: { price: unknown }) => one.price);
        const [best] = [...sold].sort((one, other) => fit(Object.values(other.options).join(" "), text) - fit(Object.values(one.options).join(" "), text));
        const pieces = /\b(two|2)\b/i.test(text) ? 2 : 1;
        return call("set_cart", { variant: best.id, quantity: pieces });
      },
      () => say("It is in your cart. Which country and postcode should it go to?"),
    ],
  },
  {
    when: /gift|present|look|find|show|mug|need/i,
    steps: [
      ({ text }) => {
        const wanted = words(text).find((word) => /^(mug|cup|plate|bowl|lamp|blanket|candle|vase)s?$/.test(word));
        const price = text.match(/(?:under|below|up to)\D{0,3}(\d+)/i)?.[1];
        return call("find_products", { ...(wanted ? { words: wanted.replace(/s$/, "") } : {}), ...(price ? { price: `..${price}` } : {}) });
      },
      ({ results }) => {
        const [first, second] = results[0].products;
        if (!first) return say("I have found nothing that fits. Shall I look for something else?");
        return say(second ? `I would take the ${first.name}. The ${second.name} is a good choice too. Which one do you like?` : `The ${first.name} fits. Shall I put it into your cart?`);
      },
    ],
  },
  { when: /./, steps: [() => say("This is a preview with prepared answers. Tell me what you are looking for, for example a mug as a gift.")] },
];

export function script(scenes: readonly Scene[], pause = 35): Model {
  return async ({ system, messages }, write, signal) => {
    const begin = messages.findLastIndex((one) => one.role === "user" && Array.isArray(one.content) && one.content.some((block) => block.type === "text"));
    const question = messages[begin]?.content as Anthropic.TextBlockParam[];
    const since = messages.slice(begin + 1);
    const results = since.flatMap((one) =>
      one.role === "user" && typeof one.content !== "string"
        ? one.content.flatMap((block) => (block.type === "tool_result" ? [block.is_error ? { failed: String(block.content) } : JSON.parse(String(block.content))] : []))
        : [],
    );
    const failed = results.find((one) => one?.failed);
    const now = { text: question.at(-1)?.text ?? "", today: system.match(/Today is (\d{4}-\d\d-\d\d)/)?.[1] ?? "", results };
    const scene = scenes.find((one) => one.when.test(now.text));
    const step = scene?.steps[since.filter((one) => one.role === "assistant").length];
    const next = failed ? say(`That did not work: ${failed.failed}`) : (step?.(now) ?? say(""));
    if ("calls" in next) {
      const content = next.calls.map(([name, input], place) => ({ type: "tool_use", id: `script_${messages.length}_${place}`, name, input }));
      return { content, stop_reason: "tool_use" } as unknown as Reply;
    }
    for (const part of next.say.match(/\S+\s*/g) ?? []) {
      if (pause) await new Promise((go) => setTimeout(go, pause));
      signal.throwIfAborted();
      write(part);
    }
    return { content: [{ type: "text", text: next.say, citations: null }], stop_reason: "end_turn" };
  };
}
