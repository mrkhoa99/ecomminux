import { defineConfig, devices } from "@playwright/test";
import { ownApp, type Site } from "./tests/check.ts";

/** Uses the built admin with a real shop. `tests/start.ts` starts both. */
export default defineConfig<{ site: Site }>({
  globalSetup: "./tests/start.ts",
  timeout: 20_000,
  expect: { timeout: 7_000 },
  workers: process.env["CI"] ? 2 : 4,
  fullyParallel: true,
  forbidOnly: !!process.env["CI"],
  reporter: "list",
  use: { baseURL: "http://127.0.0.1:4100", locale: "en-GB", trace: "retain-on-failure" },
  // The Chrome of the computer, so that no other browser is downloaded.
  projects: [
    // Those of the agents need more servers, and the first order needs an empty shop. Both have a configuration of their own.
    { name: "admin", testDir: "tests", testMatch: "*.spec.ts", testIgnore: ["agents/**", "first-order/**"] },
    // An app of one's own must pass the same tests for signing in.
    // After ours, because both change the same settings of the shop.
    { name: "own app", dependencies: ["admin"], testDir: "tests", testMatch: "sign-in.spec.ts", use: { baseURL: "http://127.0.0.1:4102", site: ownApp } },
    // Each module has its tests beside its pages.
    { name: "modules", testDir: "modules", testMatch: "*/tests/*.spec.ts" },
  ].map((one) => ({ ...one, use: { ...devices["Desktop Chrome"], channel: "chrome", ...one.use } })),
});
