import { defineConfig, devices } from "@playwright/test";

/**
 * The assistant of the staff and the storefront, with a real shop and the server of the agents. They are not in the other tests, because
 * they need `npm ci` in `agents` and `storefront` too. No AI model is used: the answers are the prepared ones.
 */
export default defineConfig({
  globalSetup: "./start.ts",
  testDir: ".",
  timeout: 30_000,
  expect: { timeout: 10_000 },
  workers: process.env["CI"] ? 2 : 4,
  fullyParallel: true,
  forbidOnly: !!process.env["CI"],
  reporter: "list",
  outputDir: "../../test-results/agents",
  use: {
    ...devices["Desktop Chrome"],
    channel: "chrome",
    locale: "en-GB",
    trace: "retain-on-failure",
    // A microphone that beeps, and nobody has to allow it.
    launchOptions: { args: ["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream"] },
  },
  projects: [
    { name: "staff", testMatch: "assistant.spec.ts", use: { baseURL: "http://127.0.0.1:4393" } },
    // After the staff, because these orders change the sums.
    { name: "shoppers", testMatch: "storefront.spec.ts", dependencies: ["staff"], use: { baseURL: "http://127.0.0.1:4394" } },
  ],
});
