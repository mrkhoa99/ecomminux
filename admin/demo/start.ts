/**
 * Starts the whole demo: a new shop with made-up data, the agents, the admin and the storefront. Needs `SHOP`, an empty database in `DATABASE_URL`, and
 * the built admin and storefront. `DEMO_CONTAINER` is the container of the database, for the times of old orders. Ends with Ctrl-C.
 *
 * Without `AGENT_SCRIPT=1`, the agents use Claude.
 */
import { type ChildProcess, spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "@playwright/test";
import { owner, password } from "../tests/people.ts";
import { build, startShop } from "../tests/shop.ts";
import { inContainer, seed } from "./seed.ts";

const root = join(import.meta.dirname, "../..");
const running: ChildProcess[] = [];
const shop = await startShop(4690);
const stop = () => {
  for (const one of running) one.kill();
  shop.stop();
  process.exit();
};
process.on("SIGINT", stop);
process.on("SIGTERM", stop);
try {
  const olga = await owner();
  const browser = await chromium.launch({ channel: "chrome" });
  const database = new URL(process.env["DATABASE_URL"] ?? "").pathname.slice(1);
  const sql = inContainer(process.env["DEMO_CONTAINER"] ?? "ecomminux-postgres-1", database);
  await seed(olga.shop, browser, sql);
  // The tests give each person a name of their own.
  sql("UPDATE access.caller SET name = 'Olga' WHERE name LIKE 'Olga %'");
  await browser.close();
  const env = { ...process.env, AGENT_ADDRESS: "http://127.0.0.1:4200" };
  const start = (folder: string, program: string, ...words: string[]) => running.push(spawn(program, words, { cwd: join(root, folder), env, stdio: ["ignore", "ignore", "inherit"] }));
  start("agents", process.execPath, "src/server.ts");
  const admin = join(shop.files, "admin");
  process.chdir(join(root, "admin"));
  build(admin, "assistant");
  start("admin", process.execPath, "node_modules/.bin/vite", "preview", "--host", "127.0.0.1", "--outDir", admin);
  // The addresses of a build are fixed in it.
  start("storefront", process.execPath, "node_modules/.bin/next", "dev", "--hostname", "127.0.0.1", "--port", "4300");
  for (const address of ["http://127.0.0.1:4200/agent/about", "http://127.0.0.1:4100/", "http://127.0.0.1:4300/"]) {
    for (let tries = 0; !(await fetch(address).then((one) => one.ok, () => false)); tries++) {
      if (tries > 200) throw new Error(`${address} does not start`);
      await new Promise((go) => setTimeout(go, 200));
    }
  }
  const person = { email: olga.email, password };
  if (process.env["DEMO_FILE"]) writeFileSync(process.env["DEMO_FILE"], JSON.stringify(person));
  console.log(`READY\nAdmin: http://127.0.0.1:4100/assistant (${person.email}, ${person.password})\nStorefront: http://127.0.0.1:4300/`);
} catch (error) {
  console.error(error);
  stop();
}
