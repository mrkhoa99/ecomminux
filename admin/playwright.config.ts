import { defineConfig, devices } from "@playwright/test";

/** Uses the built admin with a real shop. `tests/start.ts` starts both. */
export default defineConfig({
  globalSetup: "./tests/start.ts",
  timeout: 20_000,
  expect: { timeout: 7_000 },
  workers: 2,
  fullyParallel: true,
  forbidOnly: !!process.env["CI"],
  reporter: "list",
  use: { baseURL: "http://127.0.0.1:4100", locale: "en-GB", trace: "retain-on-failure" },
  // The Chrome of the computer, so that no other browser is downloaded.
  projects: [
    { name: "admin", testDir: "tests", testMatch: "*.spec.ts" },
    // Each module has its tests beside its pages.
    { name: "modules", testDir: "modules", testMatch: "*/tests/*.spec.ts" },
  ].map((one) => ({ ...one, use: { ...devices["Desktop Chrome"], channel: "chrome" } })),
});
