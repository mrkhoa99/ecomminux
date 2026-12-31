/** The real model. The key is only on this server: `ANTHROPIC_API_KEY`, or a sign-in with `ant auth login`. */
import Anthropic from "@anthropic-ai/sdk";
import { type Model, Wrong } from "./loop.ts";

export function claude(name = process.env["AGENT_MODEL"] || "claude-haiku-5-5"): Model {
  const client = new Anthropic({ timeout: 60_000 });
  return async ({ system, tools, messages }, write, signal) => {
    try {
      const stream = client.messages.stream(
        {
          model: name,
          // Thinking counts too.
          max_tokens: 8_000,
          system,
          tools: [...tools],
          messages: [...messages],
          output_config: { effort: "medium" },
          cache_control: { type: "ephemeral" },
        },
        { signal },
      );
      stream.on("text", write);
      return await stream.finalMessage();
    } catch (error) {
      if (error instanceof Anthropic.RateLimitError) throw new Wrong("Too many people are asking. Try again in a minute.");
      throw error;
    }
  };
}
