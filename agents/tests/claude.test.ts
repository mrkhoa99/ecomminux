/** The connection to Claude, with a server here in its place. So it needs no key and costs nothing. */
import assert from "node:assert/strict";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";
import { claude } from "../src/claude.ts";
import { answer, type Conversation, type Event, type Tool } from "../src/loop.ts";

const line = (type: string, own: object) => `event: ${type}\ndata: ${JSON.stringify({ type, ...own })}\n\n`;
function reply(blocks: [start: object, ...deltas: object[]][], stop_reason: string) {
  const message = { id: "msg_1", type: "message", role: "assistant", model: "m", content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 1, output_tokens: 1 } };
  const content = blocks.map(
    ([start, ...deltas], index) =>
      line("content_block_start", { index, content_block: start }) + deltas.map((delta) => line("content_block_delta", { index, delta })).join("") + line("content_block_stop", { index }),
  );
  return [line("message_start", { message }), ...content, line("message_delta", { delta: { stop_reason, stop_sequence: null }, usage: { output_tokens: 9 } }), line("message_stop", {})].join("");
}

test("Claude gets the tools, its own thoughts and the answers of the tools", async () => {
  const requests: Record<string, any>[] = [];
  const replies = [
    reply(
      [
        [{ type: "thinking", thinking: "", signature: "" }, { type: "signature_delta", signature: "signed" }],
        [{ type: "tool_use", id: "toolu_1", name: "count", input: {} }, { type: "input_json_delta", partial_json: '{"of":' }, { type: "input_json_delta", partial_json: '"mugs"}' }],
      ],
      "tool_use",
    ),
    reply([[{ type: "text", text: "" }, { type: "text_delta", text: "Three " }, { type: "text_delta", text: "mugs." }]], "end_turn"),
  ];
  const server = createServer(async (request, response) => {
    let body = "";
    for await (const part of request) body += part;
    requests.push(JSON.parse(body));
    response.writeHead(200, { "Content-Type": "text/event-stream" }).end(replies.shift());
  });
  await new Promise<void>((go) => server.listen(0, "127.0.0.1", go));
  process.env["ANTHROPIC_BASE_URL"] = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  process.env["ANTHROPIC_API_KEY"] = "a key for the test";
  const events: Event[] = [];
  const asked: unknown[] = [];
  const count: Tool<null> = { name: "count", description: "Counts", doing: "Counting", input: { type: "object" }, run: async (input) => (asked.push(input), 3) };
  const conversation: Conversation = { system: "Help", messages: [], news: [] };
  try {
    await answer({ model: claude(), tools: [count], context: null, conversation, signal: new AbortController().signal }, "How many mugs?", (event) => events.push(event));
  } finally {
    server.closeAllConnections();
    server.close();
  }
  assert.deepEqual(asked, [{ of: "mugs" }]);
  assert.deepEqual(events, [{ doing: "Counting" }, { text: "Three " }, { text: "mugs." }]);
  const [first, second] = requests;
  assert.deepEqual([first?.model, first?.system, first?.tools[0].name, first?.stream], ["claude-haiku-5-5", "Help", "count", true]);
  // Its thoughts go back unchanged, and nothing before is different.
  assert.deepEqual(second?.messages[0], first?.messages[0]);
  assert.equal(second?.messages[1].content[0].signature, "signed");
  assert.deepEqual(second?.messages[2].content, [{ type: "tool_result", tool_use_id: "toolu_1", content: "3" }]);
});
