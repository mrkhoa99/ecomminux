import assert from "node:assert/strict";
import { test } from "node:test";
import { answer, type Conversation, type Event, type Model, type Reply, type Tool, Wrong } from "../src/loop.ts";

const says = (text: string, stop_reason = "end_turn") => ({ content: [{ type: "text", text }], stop_reason }) as unknown as Reply;
const calls = (...names: string[]) =>
  ({ content: names.map((name, n) => ({ type: "tool_use", id: `c${n}`, name, input: {} })), stop_reason: "tool_use" }) as unknown as Reply;

/** Gives these replies, one after the other. */
function run(replies: Reply[], tools: Tool<null>[] = [], conversation: Conversation = { system: "", messages: [], news: [] }) {
  const events: Event[] = [];
  const rest = [...replies];
  const model: Model = async () => rest.shift() ?? says("end");
  const asked = answer({ model, tools, context: null, conversation, signal: new AbortController().signal }, "Hello", (event) => events.push(event));
  return { asked, events, conversation };
}
const tool = (name: string, own: () => Promise<unknown>): Tool<null> => ({ name, description: "", doing: `Doing ${name}`, input: { type: "object" }, run: own });

test("tools run one after the other, and what goes wrong is told to the model", async () => {
  const order: string[] = [];
  const slow = tool("slow", async () => {
    order.push("begin");
    await new Promise((go) => setTimeout(go, 20));
    order.push("end");
    return 1;
  });
  const wrong = tool("wrong", async () => {
    order.push("wrong");
    throw new Wrong("Not in this size.");
  });
  const { asked, conversation } = run([calls("slow", "wrong", "unknown"), says("Sorry")], [slow, wrong]);
  await asked;
  assert.deepEqual(order, ["begin", "end", "wrong"]);
  const results = conversation.messages[2]?.content as { content: string; is_error?: boolean }[];
  assert.deepEqual(results.map(({ content, is_error }) => [content, is_error]), [["1", undefined], ["Not in this size.", true], ["There is no such tool.", true]]);
});

test("a question without an answer leaves nothing, and its news stays", async () => {
  const conversation: Conversation = { system: "", messages: [], news: ["An order"] };
  const broken = tool("broken", () => Promise.reject(new Error("a secret address")));
  for (const replies of [[calls("broken")], [says("No", "refusal")], [says("Long", "max_tokens")], Array(20).fill(calls("other"))]) {
    await assert.rejects(run(replies, [broken], conversation).asked);
    assert.deepEqual([conversation.messages, conversation.news], [[], ["An order"]]);
  }
  await run([says("Yes")], [], conversation).asked;
  assert.equal(conversation.messages.length, 2);
  assert.deepEqual(conversation.news, []);
  assert.match(JSON.stringify(conversation.messages[0]), /News from the shop: An order/);
});
