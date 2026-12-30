/**
 * Puts the skills and the agent for AI tools into a project, and renews them: `npm run skills`. With `--check`, it only says
 * what is old. A file that the shop has changed is never written over.
 */
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

const admin = import.meta.dirname;
const source = join(admin, "skills");
/** What was put there, so that a change of the shop can be seen. */
const list = ".claude/ecomminux-skills.json";

/** `.agents/skills` is the folder that several tools share. Claude Code reads its own. */
const skillFolders = [".claude/skills", ".agents/skills"];

export type State = "new" | "same" | "old" | "changed" | "gone";
interface Known {
  version: string;
  files: Record<string, string>;
}

const hash = (text: string) => createHash("sha256").update(text).digest("hex");

/** The files for a project, by their path in it. */
export function ours(): Map<string, string> {
  const files = new Map<string, string>();
  for (const name of readdirSync(source).sort()) {
    const file = join(source, name, "SKILL.md");
    if (existsSync(file)) for (const folder of skillFolders) files.set(`${folder}/${name}/SKILL.md`, readFileSync(file, "utf8"));
  }
  for (const name of readdirSync(join(source, "agents")).sort()) {
    files.set(`.claude/agents/${name}`, readFileSync(join(source, "agents", name), "utf8"));
  }
  return files;
}

/** Compares a project with the skills of this version, and renews them if `write` is set. */
export function renew(project: string, write: boolean, wanted = ours()): Map<string, State> {
  const { version } = JSON.parse(readFileSync(join(admin, "package.json"), "utf8")) as { version: string };
  const listFile = join(project, list);
  const known: Known = existsSync(listFile) ? JSON.parse(readFileSync(listFile, "utf8")) : { version, files: {} };
  const states = new Map<string, State>();
  const next: Record<string, string> = {};

  for (const [path, text] of wanted) {
    const file = join(project, path);
    const there = existsSync(file) ? readFileSync(file, "utf8") : undefined;
    const before = known.files[path];
    const state = there === undefined ? "new" : there === text ? "same" : hash(there) === before ? "old" : "changed";
    states.set(path, state);
    if (state !== "changed") next[path] = hash(text);
    // Stays in the list, so that it is ours again if the shop takes its change back.
    else if (before) next[path] = before;
    if (write && (state === "new" || state === "old")) {
      mkdirSync(dirname(file), { recursive: true });
      writeFileSync(file, text);
    }
  }
  // Skills that this version does not have any more. The list is a file of the project, so only our own folders count.
  const isOurs = (path: string) => /^\.(claude|agents)\/(skills|agents)\/ecomminux-[a-z-]+(\/SKILL)?\.md$/.test(path);
  for (const [path, before] of Object.entries(known.files)) {
    const file = join(project, path);
    if (wanted.has(path) || !isOurs(path) || !existsSync(file)) continue;
    const isUntouched = hash(readFileSync(file, "utf8")) === before;
    states.set(path, isUntouched ? "gone" : "changed");
    if (write && isUntouched) rmSync(file);
  }
  if (write) {
    mkdirSync(dirname(listFile), { recursive: true });
    writeFileSync(listFile, `${JSON.stringify({ version, files: next }, null, 2)}\n`);
  }
  return states;
}

const words: Record<Exclude<State, "same">, { done: string; todo: string }> = {
  new: { done: "added", todo: "missing" },
  old: { done: "renewed", todo: "old" },
  gone: { done: "removed, this version does not have it", todo: "not in this version any more" },
  changed: { done: "changed by you, so it stays", todo: "changed by you" },
};

if (import.meta.main ?? process.argv[1] === import.meta.filename) {
  const { values } = parseArgs({ options: { check: { type: "boolean", default: false }, to: { type: "string", default: ".." } } });
  const project = resolve(admin, values.to);
  if (!existsSync(project)) {
    console.error(`There is no folder ${project}`);
    process.exit(1);
  }
  const states = renew(project, !values.check);
  for (const [path, state] of states) if (state !== "same") console.log(`${path}: ${words[state][values.check ? "todo" : "done"]}`);
  const all = [...states.values()];
  if (all.includes("changed")) console.log("To get ours again, remove your file and run this again. Ours are in admin/skills.");
  const isNew = !all.some((state) => state === "new" || state === "old" || state === "gone");
  if (isNew) console.log("The skills are those of this version.");
  else if (values.check) {
    console.log('Renew them with "npm run skills".');
    process.exitCode = 1;
  }
}
