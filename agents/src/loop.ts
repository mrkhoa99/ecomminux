/** Asks a model, runs the tools that it wants, and asks again. What a tool may do is decided in its code, and never by a prompt. */
import type Anthropic from "@anthropic-ai/sdk";

/** What a page shows beside the words. It comes from the shop, and not from the model. */
export interface Card {
  kind: string;
  [field: string]: unknown;
}
export type Event = { text: string } | { doing: string } | { card: Card } | { error: string } | { done: true };

export interface Tool<C> {
  name: string;
  description: string;
  input: Anthropic.Tool.InputSchema;
  /** For people, while it runs. */
  doing: string;
  /** Gives what the model reads. An error of the kind `Wrong` is told to the model, so that it can correct itself. */
  run: (input: Record<string, unknown>, context: C, show: (card: Card) => void) => Promise<unknown>;
}
/** Something that the model can correct, or should tell the person. */
export class Wrong extends Error {}

export interface Question {
  system: string;
  tools: readonly Anthropic.Tool[];
  messages: readonly Anthropic.MessageParam[];
}
export type Reply = Pick<Anthropic.Message, "content" | "stop_reason">;
/** Claude, or a script. */
export type Model = (question: Question, write: (text: string) => void, signal: AbortSignal) => Promise<Reply>;

const MOST_ROUNDS = 10;
const LONGEST_ANSWER = 30_000;

export interface Conversation {
  system: string;
  messages: Anthropic.MessageParam[];
  /** What has happened outside of the conversation. The next question begins with it. */
  news: string[];
}

export async function answer<C>(
  { model, tools, context, conversation, signal }: { model: Model; tools: readonly Tool<C>[]; context: C; conversation: Conversation; signal: AbortSignal },
  text: string,
  send: (event: Event) => void,
): Promise<void> {
  const { messages, news } = conversation;
  const [before, told] = [messages.length, news.length];
  const forModel = tools.map(({ name, description, input }) => ({ name, description, input_schema: input }));
  const blocks = [...news.map((one) => `News from the shop: ${one}`), text];
  messages.push({ role: "user", content: blocks.map((text) => ({ type: "text", text })) });
  try {
    for (let round = 0; round < MOST_ROUNDS; round++) {
      const reply = await model({ system: conversation.system, tools: forModel, messages }, (text) => send({ text }), signal);
      if (reply.stop_reason === "refusal") throw new Wrong("I cannot help with this.");
      if (reply.stop_reason === "max_tokens") throw new Wrong("The answer is too long. Ask for less at once.");
      messages.push({ role: "assistant", content: reply.content });
      // Only with this reason are the calls complete.
      if (reply.stop_reason !== "tool_use") {
        news.splice(0, told);
        return;
      }
      const results: Anthropic.ToolResultBlockParam[] = [];
      // One after the other, because two changes of one cart would meet.
      for (const call of reply.content) {
        if (call.type !== "tool_use") continue;
        results.push({ type: "tool_result", tool_use_id: call.id, ...(await runTool(tools, call, context, send)) });
      }
      messages.push({ role: "user", content: results });
    }
    throw new Wrong("This took too many steps. Ask for less at once.");
  } catch (error) {
    // Nothing of a question without an answer stays, so the next one begins with a complete conversation.
    messages.length = before;
    throw error;
  }
}

async function runTool<C>(tools: readonly Tool<C>[], call: { name: string; input: unknown }, context: C, send: (event: Event) => void) {
  const tool = tools.find((one) => one.name === call.name);
  if (!tool) return { content: "There is no such tool.", is_error: true };
  send({ doing: tool.doing });
  try {
    const input = call.input && typeof call.input === "object" ? (call.input as Record<string, unknown>) : {};
    const content = JSON.stringify(await tool.run(input, context, (card) => send({ card })));
    if (content.length > LONGEST_ANSWER) return { content: "The answer is too long. Ask for less.", is_error: true };
    return { content };
  } catch (error) {
    if (error instanceof Wrong) return { content: error.message, is_error: true };
    throw error;
  }
}

/** The answer of the shop. What it refuses is told to the model. */
export async function done<T>(asked: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<Exclude<T, undefined>> {
  const { data, error, response } = await asked;
  if (response.ok) return data as Exclude<T, undefined>;
  const { detail, problems = [] } = (error ?? {}) as { detail?: string; problems?: { field: string; message: string }[] };
  if (response.status >= 500 || !detail) throw new Error(`the shop has answered with ${response.status}`);
  throw new Wrong([detail, ...problems.map((one) => `${one.field}: ${one.message}`)].join(". "));
}

/** A field that the model has filled in. Other types are left out, and then the shop says what is missing. */
export const text = (input: Record<string, unknown>, field: string) => {
  const value = input[field];
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
};
export const whole = (input: Record<string, unknown>, field: string) => {
  const value = input[field];
  return typeof value === "number" && Number.isInteger(value) ? value : undefined;
};
