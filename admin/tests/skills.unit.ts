/** The skills for AI tools: they name only what exists, and the command writes over nothing. */
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { find } from "../modules.ts";
import { ours, renew } from "../skills.ts";

const project = join(import.meta.dirname, "../..");
const guide = readFileSync(join(project, "docs/guides/admin-pages.md"), "utf8");
const names = readdirSync(join(project, "admin/skills")).filter((name) => name !== "agents");
const texts = new Map(names.map((name) => [name, readFileSync(join(project, "admin/skills", name, "SKILL.md"), "utf8")]));
const agent = readFileSync(join(project, "admin/skills/agents/ecomminux-admin-reviewer.md"), "utf8");
const all = [...texts.entries(), ["the agent", agent] as const];

const folders: string[] = [];
const newProject = () => {
  const folder = mkdtempSync(join(tmpdir(), "skills-"));
  folders.push(folder);
  return folder;
};
after(() => folders.forEach((folder) => rmSync(folder, { recursive: true })));
const states = (project: string, write = true, wanted = ours()) => new Set(renew(project, write, wanted).values());

test("each skill has the open form", () => {
  assert.equal(names.length, 5);
  for (const [name, text] of texts) {
    const [, head = "", body = ""] = text.split(/^---$/m);
    assert.match(name, /^ecomminux-[a-z-]{1,50}$/);
    assert.equal(/^name: (.*)$/m.exec(head)?.[1], name);
    const about = /^description: (.*)$/m.exec(head)?.[1] ?? "";
    // A colon would make the head unreadable for some tools.
    assert.ok(about.length > 50 && about.length <= 1024 && !about.includes(": "), name);
    assert.ok(body.split("\n").length < 100, `${name} is long. The guide is the place for it`);
  }
});

test("everything that a skill names is there", async () => {
  for (const [name, text] of all) {
    for (const [, path = ""] of text.matchAll(/`((?:admin|modules|docs|clients)\/[^`<]*?)(?::\d+)?`/g)) {
      // The description is made by the shop, and the module of gift cards is only an example in the answer.
      if (path === "clients/typescript/api.json" || path.startsWith("admin/modules/gift_cards/")) continue;
      assert.ok(existsSync(join(project, path)), `${name}: ${path}`);
    }
    for (const [, other = ""] of text.matchAll(/`(ecomminux-admin-[a-z]+)`/g)) assert.ok(names.includes(other), `${name}: ${other}`);
  }
  const { scripts } = JSON.parse(readFileSync(join(project, "admin/package.json"), "utf8")) as { scripts: Record<string, string> };
  for (const [name, text] of [...all, ["the guide", guide] as const]) {
    for (const [, script = ""] of text.matchAll(/npm run ([a-z]+)/g)) assert.ok(scripts[script], `${name}: npm run ${script}`);
  }
});

test("the named parts of the guide are there", () => {
  const headings = new Set([...guide.matchAll(/^## (.*)$/gm)].map(([, one]) => one));
  for (const [name, text] of texts) {
    const named = [...text.matchAll(/^.*docs\/guides\/admin-pages\.md.*$/gm)].flatMap(([line]) => [...line.matchAll(/"([A-Z][^"]*)"/g)]);
    for (const [, one] of named) if (!one?.endsWith(".")) assert.ok(headings.has(one), `${name}: "${one}"`);
  }
});

test("each rule of the review is a rule of the guide", () => {
  const review = texts.get("ecomminux-admin-review") ?? "";
  const rules = [...review.matchAll(/^\|[^|]*\| ([^|]+?) \|$/gm)].flatMap(([, rule = ""]) => (rule === "Rule" ? [] : [rule]));
  assert.equal(rules.length, 15);
  const bold = [...guide.matchAll(/\*\*([^*]+)\*\*/g)].map(([, one]) => one);
  for (const rule of rules) assert.ok(bold.some((one) => one?.startsWith(rule)), rule);
});

test("there is an example for each kind of place, and it is built", async () => {
  const text = texts.get("ecomminux-admin-part") ?? "";
  const [example] = (await find("examples/gift_cards")).filter(({ name }) => name === "gift_cards");
  const parts = (example?.module.parts ?? []).map((part) => ({ place: part.place, content: String(part.content) }));
  for (const kind of ["panels", "columns", "actions", "fields", "filters"]) {
    const file = new RegExp(`^\\| \`${kind}\` \\| \`admin/examples/gift_cards/(.*)\` \\|$`, "m").exec(text)?.[1] ?? "?";
    assert.ok(parts.some((part) => part.place.endsWith(`.${kind}`) && part.content.includes(`./${file}`)), kind);
  }
});

test("the agent can only read", () => {
  assert.equal(/^tools: (.*)$/m.exec(agent)?.[1], "Read, Grep, Glob");
});

test("no skill sends something or asks for a secret", () => {
  for (const [name, text] of all) assert.doesNotMatch(text, /https?:|curl|wget|\bfetch\b|Bearer/, name);
});

test("one command puts everything into a new project, and a second one changes nothing", () => {
  const to = newProject();
  assert.deepEqual(states(to, false), new Set(["new"]));
  assert.deepEqual(readdirSync(to), []);
  execFileSync("node", ["skills.ts", "--to", to], { cwd: join(project, "admin") });
  for (const path of [".claude/skills/ecomminux-admin-page/SKILL.md", ".agents/skills/ecomminux-admin-review/SKILL.md", ".claude/agents/ecomminux-admin-reviewer.md"]) {
    assert.ok(existsSync(join(to, path)), path);
  }
  assert.deepEqual(states(to), new Set(["same"]));
  assert.equal(spawnSync("node", ["skills.ts", "--check", "--to", to], { cwd: join(project, "admin") }).status, 0);
});

test("a newer version renews what is old, and leaves what the shop has changed", () => {
  const to = newProject();
  const wanted = ours();
  const [mine = "", old = "", last = ""] = wanted.keys();
  // The version before had another text in `old`, and `last` did not exist.
  const before = new Map(wanted).set(old, "before");
  before.delete(last);
  renew(to, true, before);
  writeFileSync(join(to, mine), "ours");

  const command = spawnSync("node", ["skills.ts", "--check", "--to", to], { cwd: join(project, "admin"), encoding: "utf8" });
  assert.equal(command.status, 1);
  assert.match(command.stdout, new RegExp(`${old}: old`));
  assert.equal(readFileSync(join(to, old), "utf8"), "before");

  for (let times = 0; times < 2; times++) {
    const found = renew(to, true);
    assert.equal(found.get(mine), "changed");
    assert.equal(found.get(old), times ? "same" : "old");
    assert.equal(found.get(last), times ? "same" : "new");
    assert.equal(readFileSync(join(to, mine), "utf8"), "ours");
    assert.equal(readFileSync(join(to, old), "utf8"), wanted.get(old));
  }
});

test("a skill that ended is removed, but nothing else", () => {
  const to = newProject();
  const old = ".claude/skills/ecomminux-admin-old/SKILL.md";
  const kept = ".agents/skills/ecomminux-admin-old/SKILL.md";
  renew(to, true, new Map([...ours(), [old, "old"], [kept, "old"]]));
  writeFileSync(join(to, kept), "ours");
  writeFileSync(join(to, "important.txt"), "old");
  // Somebody wrote a file of their own into the list.
  const list = join(to, ".claude/ecomminux-skills.json");
  const known = JSON.parse(readFileSync(list, "utf8"));
  known.files["important.txt"] = known.files["../important.txt"] = known.files[old];
  writeFileSync(list, JSON.stringify(known));

  const found = renew(to, true);
  assert.deepEqual([found.get(old), found.get(kept)], ["gone", "changed"]);
  assert.deepEqual([old, kept, "important.txt"].map((path) => existsSync(join(to, path))), [false, true, true]);
});
