/** Starts a shop, the agents, the admin and the storefront. Needs an empty database in `DATABASE_URL`. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { join } from "node:path";
import { preview } from "vite";
import { owner } from "../people.ts";
import { buy, openShop, sell } from "../selling.ts";
import { build, startShop } from "../shop.ts";

const root = join(import.meta.dirname, "../../..");

export default async function start() {
  const running: ChildProcess[] = [];
  const { files, stop } = await startShop(4390);
  const end = () => {
    for (const one of running) one.kill();
    stop();
  };
  try {
    const { shop } = await owner();
    await openShop(shop);
    const mug = await sell(shop, "Stoneware mug", "24.00", ["Blue", "Sand"]);
    const plate = await sell(shop, "Dinner plate", "22.00");
    await buy([{ variant: mug, quantity: 3 }], { email: "ada@example.com" });
    await buy([{ variant: plate, quantity: 1 }], { email: "ben@example.com" });
    Object.assign(process.env, { AGENT_ADDRESS: "http://127.0.0.1:4392", AGENT_PORT: "4392", AGENT_SCRIPT: "1", NEXT_TELEMETRY_DISABLED: "1" });
    const website = join(root, "storefront");
    const next = join(website, "node_modules/.bin/next");
    // The addresses behind it are fixed in the build.
    execFileSync(next, ["build"], { cwd: website, stdio: ["ignore", "ignore", "inherit"] });
    running.push(spawn(process.execPath, ["src/server.ts"], { cwd: join(root, "agents"), stdio: ["ignore", "ignore", "inherit"] }));
    running.push(spawn(process.execPath, [next, "start", "--hostname", "127.0.0.1", "--port", "4394"], { cwd: website, stdio: ["ignore", "ignore", "inherit"] }));
    const withAssistant = join(files, "admin");
    build(withAssistant, "assistant");
    const admin = await preview({ build: { outDir: withAssistant }, preview: { host: "127.0.0.1", port: 4393 } });
    for (const address of ["http://127.0.0.1:4392/agent/about", "http://127.0.0.1:4394/"]) {
      for (let tries = 0; !(await fetch(address).then((one) => one.ok, () => false)); tries++) {
        // Another program could answer at this address.
        if (tries > 150 || running.some((one) => one.exitCode !== null)) throw new Error(`${address} does not start`);
        await new Promise((go) => setTimeout(go, 200));
      }
    }
    return async () => {
      await admin.close();
      end();
    };
  } catch (error) {
    end();
    throw error;
  }
}
