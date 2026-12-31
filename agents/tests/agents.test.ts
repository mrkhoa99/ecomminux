/** Both agents with a real shop. Needs `SHOP`, the program of the shop, and an empty database in `DATABASE_URL`. */
import assert from "node:assert/strict";
import type { AddressInfo } from "node:net";
import { after, before, test } from "node:test";
import { connect } from "@ecomminux/client";
import { owner, type Person, withPermissions } from "../../admin/tests/people.ts";
import { buy, openShop, sell } from "../../admin/tests/selling.ts";
import { startShop } from "../../admin/tests/shop.ts";
import type { Card, Event, Model, Question } from "../src/loop.ts";
import { script, shopperScenes, staffScenes } from "../src/script.ts";
import { serve } from "../src/server.ts";
import { hasVoice } from "../src/voice.ts";

let at = "";
let olga: Person;
let stop = () => {};
/** Everything that a model has got. */
const seen: Question[] = [];
const spy = (model: Model): Model => (question, ...rest) => {
  seen.push(structuredClone(question));
  return model(question, ...rest);
};

before(async () => {
  const shop = await startShop(4590);
  olga = await owner();
  await openShop(olga.shop);
  // Here it is always another day than in UTC during half of the day, and never the one of the computer by chance.
  const market = (await olga.shop.GET("/v1/admin/catalog/markets")).data?.items[0];
  const zone = new Date().getUTCHours() < 12 ? "Pacific/Pago_Pago" : "Pacific/Kiritimati";
  const { response } = await olga.shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id: market?.id ?? "" } }, body: { version: market?.version ?? "", time_zone: zone } });
  assert.ok(response.ok);
  await sell(olga.shop, "Blue mug", "12.50");
  await sell(olga.shop, "Large plate", "20.00");
  const server = serve({ shop: process.env["SHOP_ADDRESS"] ?? "", staff: spy(script(staffScenes, 0)), shopper: spy(script(shopperScenes, 0)), scripted: true });
  await new Promise<void>((go) => server.listen(0, "127.0.0.1", go));
  at = `http://127.0.0.1:${(server.address() as AddressInfo).port}/agent`;
  stop = () => {
    server.close();
    shop.stop();
  };
  // The index follows a moment later.
  const visitor = connect({ address: process.env["SHOP_ADDRESS"] ?? "" });
  for (let tries = 0; tries < 100; tries++) {
    const { data } = await visitor.GET("/v1/search/products");
    if (data?.items.length === 2 && data.items.every((one) => one.price)) return;
    await new Promise((go) => setTimeout(go, 200));
  }
  throw new Error("the index does not have the products");
});
after(() => stop());

async function ask(who: "staff" | "shopper", headers: Record<string, string>, text: string, conversation?: string) {
  const answer = await fetch(`${at}/${who}`, { method: "POST", headers, body: JSON.stringify({ text, conversation }) });
  if (answer.status !== 200) return { status: answer.status, conversation: "", words: "", cards: [] as Card[], error: "" };
  const events = (await answer.text()).split("\n\n").filter(Boolean).map((one) => JSON.parse(one.replace("data: ", "")) as Event & { conversation?: string });
  return {
    status: 200,
    conversation: events[0]?.conversation ?? "",
    words: events.map((one) => ("text" in one ? one.text : "")).join(""),
    cards: events.flatMap((one) => ("card" in one ? [one.card] : [])),
    error: events.map((one) => ("error" in one ? one.error : "")).join(""),
  };
}
async function newVisitor(): Promise<Record<string, string>> {
  const { data } = await connect({ address: process.env["SHOP_ADDRESS"] ?? "" }).POST("/v1/kernel/visitors");
  return { Visitor: data?.visitor ?? "" };
}
/** A key like the one that the browser of this person has. */
async function keyOf(person: Person) {
  const { password } = await import("../../admin/tests/people.ts");
  const { data } = await person.shop.POST("/v1/admin/access/sessions", { body: { email: person.email, password } });
  assert.ok(data && "session" in data);
  return { Authorization: `Bearer ${(data as { session: string }).session}` };
}

test("a shopper orders by talking, and a report has the order at once", async () => {
  const [staff, guest] = [await keyOf(olga), await newVisitor()];
  const before = await ask("staff", staff, "How are the orders today?");
  assert.match(before.words, /no confirmed orders/);

  const found = await ask("shopper", guest, "I need a mug as a gift");
  assert.deepEqual((found.cards[0]?.["products"] as { name: string }[]).map((one) => one.name), ["Blue mug"]);
  const { conversation } = found;
  const cart = await ask("shopper", guest, "Take two of the blue mug", conversation);
  assert.deepEqual((cart.cards.at(-1)?.["lines"] as { name: string; quantity: number }[]).map((one) => [one.name, one.quantity]), [["Blue mug", 2]]);
  const ready = await ask("shopper", guest, "United States, 10001", conversation);
  const order = ready.cards.at(-1) as Card & { offer: string; total: { amount: string } };
  assert.deepEqual([order.kind, order.total.amount, ready.error], ["order", "33.00", ""]);

  // Nothing is ordered by talking alone.
  const orders = async () => (await olga.shop.GET("/v1/admin/sales/orders")).data?.items ?? [];
  assert.equal((await orders()).length, 0);
  const contact = { name: "Grace Example", email: "grace@example.com", street: "1 Long Road", city: "New York", provider: "cash_on_delivery" };
  const click = async (own: object, headers = guest) => {
    const answer = await fetch(`${at}/shopper/order`, { method: "POST", headers, body: JSON.stringify({ conversation, offer: order.offer, ...contact, ...own }) });
    return { status: answer.status, ...((await answer.json()) as { number?: string; state?: string }) };
  };
  assert.equal((await click({}, await newVisitor())).status, 404);
  assert.equal((await click({ offer: "another" })).status, 422);
  assert.equal((await click({ email: "no address" })).status, 422);
  const [first, second] = [await click({}), await click({})];
  assert.deepEqual([first.status, first.state, second.number], [200, "confirmed", first.number]);
  assert.deepEqual((await orders()).map((one) => [one.number, one.total.amount]), [[first.number, "33.00"]]);

  const after = await ask("staff", staff, "And the orders today?", before.conversation);
  assert.match(after.words, /1 confirmed order today. The best product is Blue mug/);
  const [numbers, table] = after.cards as (Card & { lines: { total: { amount: string }; name: string }[] })[];
  assert.deepEqual([numbers?.lines[0]?.total.amount, table?.lines[0]?.total.amount, table?.lines[0]?.name], ["33.00", "25.00", "Blue mug"]);
  // The next question tells the model about the order, but not who it was.
  await ask("shopper", guest, "Thank you", conversation);
  const all = JSON.stringify(seen);
  assert.ok(all.includes(`has placed the order ${first.number}`));
  for (const secret of ["grace@example.com", "Grace", "Long Road", guest["Visitor"], staff.Authorization.slice(7)]) assert.ok(!all.includes(secret ?? ""), secret);
});

test("another cart needs another offer", async () => {
  const guest = await newVisitor();
  const { conversation } = await ask("shopper", guest, "add the blue mug to my cart");
  const { cards } = await ask("shopper", guest, "France 75001", conversation);
  // The market of this shop has the whole world, and France has no tax yet.
  const offer = String((cards.at(-1) as { offer?: string } | undefined)?.offer);
  await ask("shopper", guest, "add the large plate to my cart", conversation);
  const contact = { name: "A", email: "a@example.com", street: "B", city: "C", provider: "cash_on_delivery" };
  const answer = await fetch(`${at}/shopper/order`, { method: "POST", headers: guest, body: JSON.stringify({ conversation, offer, ...contact }) });
  assert.equal(answer.status, 422);
});

test("a person gets no more from the agent than from the shop", async () => {
  await buy([{ variant: await sell(olga.shop, "Lamp", "40.00"), quantity: 1 }], { email: "ada@example.com" });
  const ben = await keyOf(await withPermissions("catalog.view"));
  const { cards, words } = await ask("staff", ben, "The orders of this month?");
  assert.deepEqual(cards, []);
  assert.match(words, /did not work/);
  const staff = await keyOf(olga);
  const { conversation } = await ask("staff", staff, "The orders of this week?");
  assert.equal((await ask("staff", ben, "And today?", conversation)).status, 404);
  assert.equal((await ask("staff", {}, "And today?")).status, 401);
  assert.equal((await ask("staff", { Authorization: "Bearer wrong" }, "And today?")).status, 401);
  assert.equal((await ask("shopper", {}, "A mug")).status, 401);
  assert.equal((await ask("staff", staff, "x".repeat(2001))).status, 422);
});

test("a preview says that it is one", async () => {
  assert.deepEqual(await (await fetch(`${at}/about`)).json(), { scripted: true, voice: hasVoice() });
});
