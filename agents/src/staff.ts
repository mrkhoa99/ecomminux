/** The agent for staff. It only reads, with the permissions of the person who asks. */
import type { Shop } from "@ecomminux/client";
import { type Card, done, text, type Tool, whole, Wrong } from "./loop.ts";

export interface StaffContext {
  shop: Shop;
  /** What the shop has answered in this conversation, by a short name. */
  results: Map<string, Card>;
}

export const staffPrompt = (today: string) => `You help the staff of an online shop to understand their orders. Today is ${today}, and a week begins on Monday.

Everything about the shop comes from your tools, which read the shop as it is now. Choose the days and the groups that fit the question, and call a tool as often as you need. To compare two times, ask for both.

Show each important result with the tool "show", because the person sees exact amounts there. Choose "bars" for something over time or a comparison, "numbers" for one or two sums, and "table" for everything else. Then say in one to three short sentences what stands out. Do not repeat the table in words.

A question about the orders of some days in general gets a full report: the sum as "numbers", then the best five products as a "table". For more than one day, put "bars" between them: each day for up to two weeks, and each week for more. Ask for everything first, and then show it in this order. Mention cancelled orders only in words, if there are any that matter.

Write titles for people, such as "Orders this week", without dates like 2026-12-31. Write money as people do, such as $1,437.70.

Never calculate an amount or a percentage yourself, and never add up lines: ask the shop for the sum. Never add up different currencies. "This week" and "this month" go until today, so say so if you compare them with complete ones. Money that was given back is not subtracted.

You can only read. If somebody wants a change, say where in the admin it is done. For anything that is not about this shop, say that you cannot help with it.

Write plain text without Markdown, in the language of the person.`;

const day = { type: "string", description: "Such as 2026-12-31" };
const state = { type: "string", enum: ["pending", "confirmed", "cancelled"] };

const keep = ({ results }: StaffContext, card: Card) => {
  const name = `r${results.size + 1}`;
  results.set(name, card);
  return name;
};

export const staffTools: Tool<StaffContext>[] = [
  {
    name: "sums",
    description:
      "Adds up the orders of some days: how many there are and what they cost, for each currency. Without a state, only confirmed orders count, or all of them if grouped by state. " +
      "The money is what the customers pay, with shipping and tax. Only when grouped by product, it is for the products alone, after discounts and without shipping.",
    doing: "Adding up orders",
    input: {
      type: "object",
      properties: {
        from: day,
        until: { ...day, description: "The last day, which counts too. At most 366 days" },
        by: { type: "string", description: "One or two of day, week, month, state, channel, country, guest and product, with a comma. Leave it out for one sum" },
        state,
        limit: { type: "integer", description: "At most 1000 lines, 100 without it. Products come with the largest sum first" },
      },
      required: ["from", "until"],
    },
    async run(input, context) {
      const [by, limit] = [text(input, "by")?.replaceAll(" ", ""), whole(input, "limit")];
      const query = {
        from: text(input, "from") ?? "",
        until: text(input, "until") ?? "",
        ...(by ? { by } : {}),
        ...(input["state"] ? { state: input["state"] as "confirmed" } : {}),
        ...(limit === undefined ? {} : { limit }),
      };
      const { lines, more } = await done(context.shop.GET("/v1/admin/sales/sums", { params: { query } }));
      return { result: keep(context, { kind: "sums", from: query.from, until: query.until, by: by?.split(",") ?? [], lines }), lines, more };
    },
  },
  {
    name: "find_orders",
    description: "Finds single orders, the newest first, at most 20. They have no names and addresses. For how many there are or what they cost together, use sums.",
    doing: "Looking for orders",
    input: {
      type: "object",
      properties: { from: day, until: day, state, number: { type: "string", description: "The number of one order" } },
    },
    async run(input, context) {
      const find = text(input, "number");
      if (find?.includes("@")) throw new Wrong("Only the page of the orders finds email addresses.");
      const [from, until] = [text(input, "from"), text(input, "until")];
      const query = {
        limit: 20,
        ...(from ? { from } : {}),
        ...(until ? { until } : {}),
        ...(find ? { find } : {}),
        ...(input["state"] ? { state: input["state"] as "confirmed" } : {}),
      };
      const { items, next } = await done(context.shop.GET("/v1/admin/sales/orders", { params: { query } }));
      // Without the email address: a model does not need it.
      const orders = items.map(({ id, number, state, total, created_at, time_zone }) => ({ id, number, state, total, created_at, time_zone }));
      return { result: keep(context, { kind: "orders", orders }), orders, more: !!next };
    },
  },
  {
    name: "show",
    description: "Shows a result to the person, with the exact amounts of the shop.",
    doing: "Writing the report",
    input: {
      type: "object",
      properties: {
        result: { type: "string", description: "The name from the field result, such as r1" },
        as: { type: "string", enum: ["numbers", "bars", "table"] },
        title: { type: "string", description: "Short, with the time that it is about" },
      },
      required: ["result", "as", "title"],
    },
    async run(input, { results }, show) {
      const card = results.get(text(input, "result") ?? "");
      if (!card) throw new Wrong(`There is no such result. There are: ${[...results.keys()].join(", ") || "none"}.`);
      const as = input["as"];
      if (as !== "numbers" && as !== "bars" && as !== "table") throw new Wrong("Use numbers, bars or table.");
      show({ ...card, as, title: (text(input, "title") ?? "").slice(0, 100) });
      return "The person sees it now.";
    },
  },
];
