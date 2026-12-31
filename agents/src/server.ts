/** The server of both agents. A proxy puts it behind the address of the shop, at `/agent`. */
import { createHash, randomUUID } from "node:crypto";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { connect, type Shop } from "@ecomminux/client";
import { claude } from "./claude.ts";
import { answer, type Conversation, done, type Event, type Model, type Tool, Wrong } from "./loop.ts";
import { script, shopperScenes, staffScenes } from "./script.ts";
import { place, type ShopperContext, shopperPrompt, shopperTools } from "./shopper.ts";
import { type StaffContext, staffPrompt, staffTools } from "./staff.ts";
import { hasVoice, voiceFile } from "./voice.ts";

export interface Options {
  /** Of the shop, such as `http://127.0.0.1:4000`. */
  shop: string;
  staff: Model;
  shopper: Model;
  /** The pages tell everybody. */
  scripted: boolean;
  /** Of all people together, because each question costs money. */
  questionsPerHour?: number;
}

const LONGEST_QUESTION = 2_000;
const MOST_QUESTIONS = 40;
const MOST_CONVERSATIONS = 500;
const HOURS = 2;

interface Kept<C> {
  /** Not the key itself. */
  owner: string;
  conversation: Conversation;
  context: C;
  questions: number;
  usedAt: number;
  isBusy: boolean;
}
class Refused extends Error {
  readonly status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function read(request: IncomingMessage): Promise<Record<string, unknown>> {
  let text = "";
  for await (const part of request.setEncoding("utf8")) {
    text += part;
    if (text.length > 20_000) throw new Refused(413, "This is too long.");
  }
  try {
    const body: unknown = JSON.parse(text);
    if (body && typeof body === "object") return body as Record<string, unknown>;
  } catch {}
  throw new Refused(400, "Send JSON.");
}
const field = (body: Record<string, unknown>, name: string, most = 200) => {
  const value = body[name];
  if (typeof value !== "string" || !value.trim() || value.length > most) throw new Refused(422, `${name}: 1 to ${most} characters`);
  return value.trim();
};

/** The conversations of one agent. They are only in memory, and end after some hours. */
class Conversations<C> {
  readonly #all = new Map<string, Kept<C>>();

  async open(id: unknown, secret: string, begin: () => Promise<{ system: string; context: C }>): Promise<[string, Kept<C>]> {
    const owner = createHash("sha256").update(secret).digest("hex");
    const now = Date.now();
    for (const [old, { usedAt, isBusy }] of this.#all) if (!isBusy && now - usedAt > HOURS * 3_600_000) this.#all.delete(old);
    if (id !== undefined) {
      const kept = this.#all.get(String(id));
      // The same answer for one of somebody else.
      if (!kept || kept.owner !== owner) throw new Refused(404, "This conversation has ended. Begin a new one.");
      if (kept.isBusy) throw new Refused(409, "Wait for the answer first.");
      kept.usedAt = now;
      return [String(id), kept];
    }
    const { system, context } = await begin();
    if (this.#all.size >= MOST_CONVERSATIONS) {
      const oldest = [...this.#all].filter(([, one]) => !one.isBusy).sort(([, one], [, other]) => one.usedAt - other.usedAt)[0];
      if (oldest) this.#all.delete(oldest[0]);
    }
    const kept: Kept<C> = { owner, context, conversation: { system, messages: [], news: [] }, questions: 0, usedAt: now, isBusy: false };
    const name = randomUUID();
    this.#all.set(name, kept);
    return [name, kept];
  }
}

export function serve({ shop: address, staff, shopper, scripted, questionsPerHour = 300 }: Options) {
  const [ofStaff, ofShoppers] = [new Conversations<StaffContext>(), new Conversations<ShopperContext>()];
  let asked: number[] = [];

  async function talk<C>(model: Model, tools: readonly Tool<C>[], [id, kept]: [string, Kept<C>], text: string, response: ServerResponse) {
    const now = Date.now();
    asked = asked.filter((one) => now - one < 3_600_000);
    if (asked.length >= questionsPerHour) throw new Refused(429, "The agent has too much to do. Try again later.");
    if (kept.questions >= MOST_QUESTIONS) throw new Refused(422, "This conversation is very long. Begin a new one.");
    asked.push(now);
    kept.questions++;
    kept.isBusy = true;
    const gone = new AbortController();
    response.on("close", () => gone.abort());
    response.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store", "X-Accel-Buffering": "no" });
    const send = (event: Event | { conversation: string }) => void response.write(`data: ${JSON.stringify(event)}\n\n`);
    send({ conversation: id });
    try {
      await answer({ model, tools, context: kept.context, conversation: kept.conversation, signal: gone.signal }, text, send);
      send({ done: true });
    } catch (error) {
      if (!(error instanceof Wrong) && !gone.signal.aborted) console.error(error);
      send({ error: error instanceof Wrong ? error.message : "The agent cannot answer now. Try again later." });
    } finally {
      kept.isBusy = false;
      response.end();
    }
  }

  async function handle(request: IncomingMessage, response: ServerResponse) {
    const at = `${request.method} ${new URL(request.url ?? "/", "http://agent").pathname}`;
    const json = (value: unknown) => void response.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-store" }).end(JSON.stringify(value));
    if (at === "GET /agent/about") return json({ scripted, voice: hasVoice() });
    if (at.startsWith("GET /agent/voice/")) {
      const found = await voiceFile(at.slice("GET /agent/voice/".length));
      if (!found) throw new Refused(404, "There is nothing here.");
      return void response.writeHead(200, found.headers).end(found.body);
    }
    if (at === "POST /agent/staff") {
      const key = request.headers.authorization?.replace(/^Bearer /, "");
      if (!key) throw new Refused(401, "Sign in first.");
      const body = await read(request);
      const text = field(body, "text", LONGEST_QUESTION);
      const shop = connect({ address, key });
      const { response: me } = await shop.GET("/v1/admin/access/me");
      if (!me.ok) throw new Refused(me.status === 401 ? 401 : 502, "Sign in again.");
      const kept = await ofStaff.open(body["conversation"], key, async () => ({ system: staffPrompt(await todayOf(shop)), context: { shop, results: new Map() } }));
      return talk(staff, staffTools, kept, text, response);
    }
    const visitor = request.headers["visitor"];
    if (typeof visitor !== "string" || !visitor) throw new Refused(at.startsWith("POST /agent/shopper") ? 401 : 404, "There is nothing here.");
    if (at === "POST /agent/shopper") {
      const body = await read(request);
      const text = field(body, "text", LONGEST_QUESTION);
      const kept = await ofShoppers.open(body["conversation"], visitor, async () => {
        const channel = body["channel"] === undefined ? "default" : field(body, "channel");
        const shop = connect({ address, visitor });
        const { name, time_zone } = await done(shop.GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel } } }));
        await done(shop.GET("/v1/cart/channels/{channel}", { params: { path: { channel } } }));
        return { system: shopperPrompt(name, dayIn(time_zone)), context: { shop, channel } };
      });
      return talk(shopper, shopperTools, kept, text, response);
    }
    if (at === "POST /agent/shopper/order") {
      const body = await read(request);
      const [, kept] = await ofShoppers.open(field(body, "conversation"), visitor, () => Promise.reject(new Refused(404, "There is no conversation.")));
      const [name, email, street, city, provider] = ["name", "email", "street", "city", "provider"].map((one) => field(body, one)) as [string, string, string, string, string];
      kept.isBusy = true;
      try {
        const order = await place(kept.context, field(body, "offer"), { name, email, street, city, provider });
        kept.conversation.news.push(`The shopper has placed the order ${order.number}. Its state is ${order.state}. The cart is empty now.`);
        return json(order);
      } finally {
        kept.isBusy = false;
      }
    }
    throw new Refused(404, "There is nothing here.");
  }

  return createServer((request, response) => {
    handle(request, response).catch((error: unknown) => {
      const status = error instanceof Refused ? error.status : error instanceof Wrong ? 422 : 502;
      if (status === 502) console.error(error);
      const message = status === 502 ? "The shop does not answer." : (error as Error).message;
      if (!response.headersSent) response.writeHead(status, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ message }));
    });
  });
}

const dayIn = (timeZone: string) => new Intl.DateTimeFormat("en-CA", { timeZone, dateStyle: "short" }).format(new Date());

/** An order has the day of its shop, so "today" is the one of the shop too, and not of the person who asks. */
async function todayOf(shop: Shop): Promise<string> {
  const { data } = await shop.GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel: "default" } } });
  return dayIn(data?.time_zone ?? "UTC");
}

if (process.argv[1] === import.meta.filename) {
  const scripted = process.env["AGENT_SCRIPT"] === "1";
  const model = scripted ? undefined : claude();
  const port = Number(process.env["AGENT_PORT"] || 4200);
  const options = { shop: process.env["SHOP_ADDRESS"] || "http://127.0.0.1:4000", scripted, questionsPerHour: Number(process.env["AGENT_QUESTIONS_PER_HOUR"] || 300) };
  serve({ ...options, staff: model ?? script(staffScenes), shopper: model ?? script(shopperScenes) }).listen(port, "127.0.0.1", () =>
    console.log(`The agents listen at http://127.0.0.1:${port}${scripted ? ", with prepared answers and without an AI model" : ""}`),
  );
}
