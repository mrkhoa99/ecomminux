/**
 * `npm run look -- /gift_cards` starts a shop for tests, opens the page in Chrome in each state, and makes pictures. It never
 * uses a shop that is running, so that nothing real can change.
 */
import { join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import type { Shop } from "@ecomminux/client";
import type { Looked } from "./look-at.ts";

const project = join(import.meta.dirname, "..");
const usual = "postgres://postgres:postgres@127.0.0.1:54320/admin_look";

/** Says why this is not a database for tests, or nothing. The name and the computer must both say that it is one. */
export function whyNot(database: string): string | undefined {
  let url: URL;
  try {
    url = new URL(database);
  } catch {
    return "DATABASE_URL is not an address";
  }
  if (!["127.0.0.1", "localhost", "[::1]"].includes(url.hostname)) return "the database is on another computer";
  if (!/^\/[a-z0-9_]+_(look|test)$/.test(url.pathname)) return 'the name of the database must end with "_look" or "_test"';
  // They could name another computer.
  if (url.search) return "DATABASE_URL must not have options after the name";
  return undefined;
}

/** Only what the shop for tests needs, so that it finds no email server, no storage and no key of a real one. */
export function onlyForTests(all: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const wanted = ["PATH", "HOME", "TMPDIR", "SHOP", "DATABASE_URL", "ADMIN_MODULES"];
  return Object.fromEntries(wanted.flatMap((name) => (all[name] ? [[name, all[name]]] : [])));
}

function report({ pictures, findings, keyboard, requests }: Looked) {
  const path = (file: string) => relative(project, file);
  console.log("Pictures:");
  for (const { state, file } of pictures) console.log(`  ${state}: ${path(file)}`);
  console.log("\nThe tab key reaches, in this order:");
  keyboard.forEach((name, number) => console.log(`  ${number + 1}. ${name}`));
  if (requests.length === 0) console.log("\nThe page asks the shop nothing, so there is no picture of empty, loading and error.");
  else console.log(`\nThe page reads: ${requests.join(", ")}`);
  console.log(findings.length ? "\nMeasured problems:" : "\nNo problem was measured. Look at the pictures too.");
  for (const { state, what, picture } of findings) console.log(`  [${state}] ${what}\n    ${path(picture)}`);
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { data: { type: "string" }, click: { type: "string", multiple: true, default: [] }, app: { type: "string" } },
  });
  const [address] = positionals;
  if (!address?.startsWith("/")) throw new Error('say which page, such as "npm run look -- /gift_cards"');
  const env: NodeJS.ProcessEnv & { DATABASE_URL: string } = { ...onlyForTests(process.env), DATABASE_URL: process.env["DATABASE_URL"] ?? usual };
  const why = whyNot(env.DATABASE_URL);
  if (why) throw new Error(`${why}. Only a database for tests is used`);
  for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name];
  Object.assign(process.env, env);

  // Only now, because they read the environment.
  const { chromium } = await import("@playwright/test");
  const { preview } = await import("vite");
  const { build, startShop } = await import("./tests/shop.ts");
  const { enterPassword, owner } = await import("./tests/people.ts");
  const { lookAt } = await import("./look-at.ts");
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const { files, stop } = await startShop(4492);
    try {
      const outDir = join(files, "website");
      if (values.app) build(outDir, "", resolve(project, values.app, "vite.config.ts"));
      else build(outDir, env["ADMIN_MODULES"]);
      const website = await preview({ build: { outDir }, preview: { host: "127.0.0.1", port: 4110 } });
      try {
        const person = await owner();
        // Makes what the page shows, and can give the address of a record that it has made.
        const { default: fill } = values.data
          ? ((await import(pathToFileURL(resolve(project, values.data)).href)) as { default: (shop: Shop) => Promise<string | void> })
          : { default: undefined };
        const made = await fill?.(person.shop);
        const context = await browser.newContext({ baseURL: "http://127.0.0.1:4110", locale: "en-GB" });
        const page = await context.newPage();
        await page.goto("/");
        await enterPassword(page, person);
        await page.getByRole("button", { name: "Sign out" }).waitFor();
        await page.close();
        const folder = join(import.meta.dirname, "test-results/look");
        report(await lookAt(context, { address: made ?? address, click: values.click, folder }));
      } finally {
        await website.close();
      }
    } finally {
      stop();
    }
  } finally {
    await browser.close();
  }
}

if (import.meta.main ?? process.argv[1] === import.meta.filename) {
  try {
    await main();
    process.exit(0);
  } catch (error) {
    console.error(`Could not look: ${error instanceof Error ? error.message : error}`);
    console.error("So nothing is known about the page. What it needs is in docs/guides/new-admin-ui.md.");
    process.exit(2);
  }
}
