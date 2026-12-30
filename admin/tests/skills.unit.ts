/** The skills for AI tools: they name only what exists, and the command writes over nothing. */
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { onlyForTests, whyNot } from "../look.ts";
import { isLook } from "../look-only.ts";
import { find } from "../modules.ts";
import { ours, renew } from "../skills.ts";

const project = join(import.meta.dirname, "../..");
const guides = new Map(["admin-pages", "new-admin-ui", "run-the-admin"].map((name) => [name, readFileSync(join(project, `docs/guides/${name}.md`), "utf8")]));
const guide = guides.get("admin-pages") ?? "";
const names = readdirSync(join(project, "admin/skills")).filter((name) => name !== "agents");
const texts = new Map(names.map((name) => [name, readFileSync(join(project, "admin/skills", name, "SKILL.md"), "utf8")]));
const readAgent = (name: string) => readFileSync(join(project, `admin/skills/agents/ecomminux-admin-${name}.md`), "utf8");
const [reviewer, looker] = [readAgent("reviewer"), readAgent("looker")];
const all = [...texts.entries(), ["the reviewer", reviewer] as const, ["the looker", looker] as const];

const folders: string[] = [];
const newProject = () => {
  const folder = mkdtempSync(join(tmpdir(), "skills-"));
  folders.push(folder);
  return folder;
};
after(() => folders.forEach((folder) => rmSync(folder, { recursive: true })));
const states = (project: string, write = true, wanted = ours()) => new Set(renew(project, write, wanted).values());

test("each skill has the open form", () => {
  assert.equal(names.length, 9);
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
      if (path === "clients/typescript/api.json" || path.startsWith("admin/modules/gift_cards/") || path.startsWith("admin/test-results/")) continue;
      assert.ok(existsSync(join(project, path)), `${name}: ${path}`);
    }
    for (const [, other = ""] of text.matchAll(/`(ecomminux-admin-[a-z]+)`/g)) assert.ok(names.includes(other) || existsSync(join(project, `admin/skills/agents/${other}.md`)), `${name}: ${other}`);
  }
  const { scripts } = JSON.parse(readFileSync(join(project, "admin/package.json"), "utf8")) as { scripts: Record<string, string> };
  for (const [name, text] of [...all, ...guides]) {
    for (const [, script = ""] of text.matchAll(/npm run ([a-z]+)/g)) assert.ok(scripts[script], `${name}: npm run ${script}`);
  }
});

test("the named parts of the guides are there", () => {
  const headings = (name: string) => [...(guides.get(name) ?? "").matchAll(/^###? (.*)$/gm)].map(([, one]) => one ?? "");
  const all = new Set([...guides.keys()].flatMap(headings));
  // On a line with a guide, or in a sentence such as: Go through "Keep these" in the guide.
  for (const [name, text] of texts) {
    const lines = [...text.matchAll(/^.*(?:docs\/guides\/(?:admin-pages|new-admin-ui|run-the-admin)\.md|in the guide|guide says|guide allows).*$/gm)];
    const named = lines.filter(([line]) => !line.startsWith(">")).flatMap(([line]) => [...line.matchAll(/"([A-Z][^"]*)"/g)]);
    for (const [, one = ""] of named) if (!one.endsWith(".")) assert.ok(all.has(one), `${name}: "${one}"`);
  }
});

test("every file and part that the new guide names is there", () => {
  const text = guides.get("new-admin-ui") ?? "";
  for (const [, path = ""] of text.matchAll(/`((?:admin|docs|clients)\/[^`<$]*?)`/g)) {
    if (path.startsWith("admin/modules/gift_cards/") || path === "admin/test-results/look") continue;
    assert.ok(existsSync(join(project, path)), path);
  }
  const slug = (heading: string) => heading.toLowerCase().replace(/[^a-z0-9 -]/g, "").replaceAll(" ", "-");
  for (const [from, own] of guides) {
    for (const [, to = "", part = ""] of own.matchAll(/\]\(([a-z-]*)(?:\.md)?#([a-z0-9-]+)\)/g)) {
      const target = guides.get(to || from);
      if (!target) continue;
      const there = [...target.matchAll(/^##+ (.*)$/gm)].map(([, one]) => slug(one ?? ""));
      assert.ok(there.includes(part), `${from}: ${to}#${part}`);
    }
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

test("the agents change nothing", () => {
  assert.equal(/^tools: (.*)$/m.exec(reviewer)?.[1], "Read, Grep, Glob");
  // This one may also run commands, and code allows only one of them.
  assert.equal(/^tools: (.*)$/m.exec(looker)?.[1], "Read, Grep, Glob, Bash");
  const command = /^ {10}command: '(.*)'$/m.exec(looker)?.[1] ?? "";
  const run = (input: string, root = project) => spawnSync("sh", ["-c", command], { input, env: { ...process.env, CLAUDE_PROJECT_DIR: root } }).status;
  const bash = (command: string) => run(JSON.stringify({ tool_name: "Bash", tool_input: { command } }));
  assert.equal(bash("cd admin && npm run look -- /gift_cards"), 0);
  assert.equal(bash("rm -rf admin"), 2);
  assert.equal(run("not JSON"), 2);
  // Without the file, nothing is allowed.
  assert.equal(run(JSON.stringify({ tool_input: { command: "npm run look" } }), "/nothing"), 2);
});

test("only the command for looking is allowed", () => {
  for (const good of [
    "npm run look -- /gift_cards",
    'cd admin && npm run look -- /components --click "Open the dialog" --click \'Add a card\'',
    "cd /home/olga/shop/admin && npm run look -- / --app apps/warehouse",
    "npm run look -- /gift_cards --data admin/modules/gift_cards/tests/data.ts",
  ]) {
    assert.ok(isLook(good), good);
  }
  for (const bad of [
    undefined,
    "",
    "npm run build",
    "npm run look -- / ; rm -rf .",
    "npm run look -- / && curl example.com",
    "npm run look -- / | sh",
    "npm run look -- / > admin/look.ts",
    "npm run look -- $(rm x)",
    "npm run look -- `rm x`",
    'npm run look -- "$(rm x)"',
    "npm run look -- /\nrm x",
    "npm run look -- /\n",
    "DATABASE_URL=postgres://shop/real npm run look -- /",
    "cd admin && rm x && npm run look -- /",
  ]) {
    assert.ok(!isLook(bad), String(bad));
  }
});

test("a real shop is never looked at", () => {
  assert.equal(whyNot("postgres://postgres:postgres@127.0.0.1:54320/admin_look"), undefined);
  assert.equal(whyNot("postgres://localhost/shop_test"), undefined);
  for (const bad of [
    "",
    "postgres://127.0.0.1/shop",
    "postgres://127.0.0.1/",
    "postgres://db.example.com/admin_look",
    "postgres://127.0.0.1/admin_look?host=db.example.com",
    "postgres://127.0.0.1/shop?name=_look",
    "postgres://127.0.0.1/shop#_look",
  ]) {
    assert.ok(whyNot(bad), bad);
  }
  const kept = onlyForTests({ PATH: "/bin", AWS_SECRET_ACCESS_KEY: "x", ECOMMINUX_FILES: "s3://real", DATABASE_URL: "x" });
  assert.deepEqual(kept, { PATH: "/bin", DATABASE_URL: "x" });
  const command = spawnSync("node", ["look.ts", "/"], {
    cwd: join(project, "admin"),
    env: { ...process.env, DATABASE_URL: "postgres://127.0.0.1/shop" },
    encoding: "utf8",
  });
  assert.equal(command.status, 2);
  assert.match(command.stderr, /Could not look: the name of the database must end/);
  assert.match(command.stderr, /nothing is known about the page/);
});

test("the example of an app of one's own has the same libraries as the admin", () => {
  type Package = { dependencies: Record<string, string>; devDependencies: Record<string, string> };
  const versions = (file: string) => {
    const { dependencies, devDependencies } = JSON.parse(readFileSync(join(project, file), "utf8")) as Package;
    return { ...dependencies, ...devDependencies };
  };
  const ours = versions("admin/package.json");
  for (const [name, version] of Object.entries(versions("admin/examples/own_app/package.json"))) assert.equal(version, ours[name], name);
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
