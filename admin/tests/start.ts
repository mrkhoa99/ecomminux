/**
 * Starts a shop and the built admin. Needs `SHOP`, the program of the shop, `DATABASE_URL` with an empty database, and
 * `npm run build` before.
 */
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { preview } from "vite";

const program = process.env["SHOP"] ?? "../target/debug/ecomminux";
const address = "http://127.0.0.1:4490";

export default async function start() {
  const files = mkdtempSync(join(tmpdir(), "admin-"));
  // The same admin with two modules more. In its own process, because Playwright changes how files are imported.
  const outDir = join(files, "admin");
  const more = { ...process.env, ADMIN_MODULES: "examples/gift_cards,tests/modules/broken_parts" };
  execFileSync("node_modules/.bin/vite", ["build", "--logLevel", "error", "--outDir", outDir], { env: more });
  const key = execFileSync(program, ["new-key"]).toString().trim();
  Object.assign(process.env, { ECOMMINUX_FILES: files, ECOMMINUX_ENCRYPTION_KEYS: key, SHOP_ADDRESS: address });
  const running = spawn(program, ["run", "--listen", "127.0.0.1:4490", "--ops-listen", "127.0.0.1:4491"], {
    // All tests come from one computer, so the limit for passwords would stop them.
    env: { RUST_LOG: "error", ...process.env, ECOMMINUX_REQUESTS_PER_MINUTE: "0" },
    stdio: ["ignore", "ignore", "inherit"],
  });
  for (let tries = 0; ; tries++) {
    const isReady = await fetch(`${address}/v1/kernel/description`).then((answer) => answer.ok, () => false);
    if (isReady) break;
    if (tries > 300 || running.exitCode !== null) throw new Error("the shop does not start");
    await new Promise((go) => setTimeout(go, 200));
  }
  const website = await preview({ preview: { host: "127.0.0.1" } });
  const withModules = await preview({ build: { outDir }, preview: { host: "127.0.0.1", port: 4101 } });
  return async () => {
    await website.close();
    await withModules.close();
    running.kill();
    rmSync(files, { recursive: true });
  };
}
