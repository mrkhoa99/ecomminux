/** Starts a real shop, and puts the admin into a browser. Needs `SHOP`, the program of the shop, and `DATABASE_URL`. */
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const program = () => process.env["SHOP"] ?? "../target/debug/ecomminux";

/** Uses two ports, the given one and the next. */
export async function startShop(port: number): Promise<{ files: string; stop: () => void }> {
  const files = mkdtempSync(join(tmpdir(), "admin-"));
  const address = `http://127.0.0.1:${port}`;
  const key = execFileSync(program(), ["new-key"]).toString().trim();
  Object.assign(process.env, { ECOMMINUX_FILES: files, ECOMMINUX_ENCRYPTION_KEYS: key, SHOP_ADDRESS: address });
  const running = spawn(program(), ["run", "--listen", `127.0.0.1:${port}`, "--ops-listen", `127.0.0.1:${port + 1}`], {
    // All requests come from one computer, so the limit for passwords would stop them.
    env: { RUST_LOG: "error", ...process.env, ECOMMINUX_REQUESTS_PER_MINUTE: "0" },
    stdio: ["ignore", "ignore", "inherit"],
  });
  const stop = () => {
    running.kill();
    rmSync(files, { recursive: true, force: true });
  };
  for (let tries = 0; ; tries++) {
    const isReady = await fetch(`${address}/v1/kernel/description`).then((answer) => answer.ok, () => false);
    // Another program could answer at this address.
    if (isReady && running.exitCode === null) return { files, stop };
    if (tries > 300 || running.exitCode !== null) {
      stop();
      throw new Error("the shop does not start");
    }
    await new Promise((go) => setTimeout(go, 200));
  }
}

/** Builds in a process of its own, because Playwright changes how files are imported. */
export function build(outDir: string, modules = "", config = "vite.config.ts") {
  const env = { ...process.env, ADMIN_MODULES: modules };
  const words = ["build", "--config", config, "--logLevel", "error", "--emptyOutDir", "--outDir", outDir];
  execFileSync(join(import.meta.dirname, "../node_modules/.bin/vite"), words, { env, stdio: ["ignore", "ignore", "inherit"] });
}
