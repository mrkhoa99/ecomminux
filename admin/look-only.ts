/**
 * Lets the agent `ecomminux-admin-looker` run `npm run look` and no other command. Claude Code asks this before each command.
 * It is code, because a sentence in the text of an agent stops nobody.
 */
import { readFileSync } from "node:fs";

/** Nothing that would start a second command, write a file or set a variable. */
export const isLook = (command: unknown) =>
  typeof command === "string" && /^(cd "?[\w./-]+"? && )?npm run look( --( ("[\w ./$:?=&-]*"|'[\w ./$:?=&-]*'|[\w./:=-]+))+)?$/.test(command);

if (import.meta.main ?? process.argv[1] === import.meta.filename) {
  let command: unknown;
  try {
    command = JSON.parse(readFileSync(0, "utf8")).tool_input.command;
  } catch {
    // Nothing that can be read is allowed.
  }
  if (!isLook(command)) {
    console.error("Only one command is allowed: cd admin && npm run look -- /address");
    process.exit(2);
  }
}
