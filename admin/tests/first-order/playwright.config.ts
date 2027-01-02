import { defineConfig, devices } from "@playwright/test";

/**
 * From an empty shop to the first order. It is not in the other tests, because they begin with a shop that is set up already, and a step that
 * is missing in the admin would not be found there.
 */
export default defineConfig({
  globalSetup: "./start.ts",
  testDir: ".",
  // One long way through the whole admin.
  timeout: 120_000,
  expect: { timeout: 10_000 },
  forbidOnly: !!process.env["CI"],
  reporter: "list",
  outputDir: "../../test-results/first-order",
  use: { ...devices["Desktop Chrome"], channel: "chrome", baseURL: "http://127.0.0.1:4593", locale: "en-GB", trace: "retain-on-failure" },
});
