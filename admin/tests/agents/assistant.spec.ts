import { expect, isUsable, test } from "../check.ts";
import { owner, signIn, withPermissions } from "../people.ts";
import { speakable } from "./speaking.ts";

const report = "section.assistant-report";

test("staff ask, and get a report with the numbers of the shop", async ({ page }) => {
  const olga = await owner();
  await signIn(page, olga);
  await page.getByRole("link", { name: "Assistant" }).click();
  // Nobody may take prepared sentences for those of an AI model.
  await expect(page.getByText("Scripted preview")).toBeVisible();
  await isUsable(page);
  await page.getByRole("button", { name: "Show me the orders of this week" }).click();
  const { data } = await olga.shop.GET("/v1/admin/sales/orders");
  const cents = (data?.items ?? []).reduce((sum, one) => sum + Math.round(Number(one.total.amount) * 100), 0);
  expect(data?.items).toHaveLength(2);
  const numbers = page.locator(report).filter({ hasText: "Orders this week" });
  await expect(numbers.locator("strong")).toContainText((cents / 100).toFixed(2));
  await expect(numbers).toContainText("2 orders");
  await expect(page.locator(".assistant-bars li").last()).toContainText("2 orders");
  const mug = page.getByRole("row", { name: /Stoneware mug/ });
  await expect(mug.getByRole("cell", { name: "3", exact: true })).toBeVisible();
  await expect(mug).toContainText("72.00");
  await expect(page.getByText("This week has 2 confirmed orders until today")).toBeVisible();
  await expect(page.locator("ol[aria-busy=false]")).toBeVisible();
  await isUsable(page);
  // The next question belongs to the same conversation, and a new one begins empty.
  await page.getByLabel("Your question").fill("How are the orders today?");
  await page.keyboard.press("Enter");
  await expect(page.getByText("So far there are 2 confirmed orders today")).toBeVisible();
  await page.getByRole("button", { name: "New conversation" }).click();
  await expect(page.locator(report)).toHaveCount(0);
});

test("without the permission, there is no assistant", async ({ page }) => {
  await signIn(page, await withPermissions("catalog.view"));
  await expect(page.getByRole("link", { name: "Assistant" })).toHaveCount(0);
  await page.goto("/assistant");
  await expect(page.getByText("What do you want to know")).toHaveCount(0);
});

test("an agent that does not answer is explained, and can be asked again", async ({ page }) => {
  await signIn(page, await owner(), "/assistant");
  await page.route("**/agent/staff", (route) => route.abort(), { times: 1 });
  await page.getByRole("button", { name: "How are the orders today?" }).click();
  await expect(page.getByRole("alert")).toContainText("does not answer");
  await page.getByLabel("Your question").fill("today?");
  await page.keyboard.press("Enter");
  await expect(page.getByText("confirmed orders today")).toBeVisible();
});

test("staff speak, and their words are asked", async ({ page }) => {
  await speakable(page, "How are the orders today?");
  await signIn(page, await owner(), "/assistant");
  await page.getByRole("button", { name: "Speak" }).click();
  const question = page.getByLabel("Your question");
  await expect(question).toHaveValue("How are");
  await isUsable(page);
  await expect(question).toHaveValue("How are the orders today?");
  // After the pause at the end of a sentence, without another click.
  await expect(page.getByText("confirmed orders today")).toBeVisible();
  await expect(page.locator(".assistant-question")).toContainText("How are the orders today?");
  await expect(page.getByRole("button", { name: "Speak" })).toBeVisible();
});

test("whoever stops before a word asks nothing", async ({ page }) => {
  await speakable(page, "");
  await signIn(page, await owner(), "/assistant");
  await page.getByRole("button", { name: "Speak" }).click();
  await expect(page.getByPlaceholder("Listening…")).toBeVisible();
  await page.getByRole("button", { name: "Stop" }).click();
  await expect(page.getByRole("button", { name: "Speak" })).toBeVisible();
  await expect(page.locator(".assistant-question")).toHaveCount(0);
});

test("without a microphone, or with a broken model, people can type", async ({ page }) => {
  await speakable(page, "never heard");
  await page.addInitScript(() => {
    navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException("no", "NotAllowedError"));
  });
  await signIn(page, await owner(), "/assistant");
  await page.getByRole("button", { name: "Speak" }).click();
  await expect(page.getByRole("alert")).toContainText("does not give the microphone");
  await page.route("**/agent/voice/voice.js", (route) => route.abort());
  await page.reload();
  await page.getByRole("button", { name: "Speak" }).click();
  await expect(page.getByRole("alert")).toContainText("Please type");
  await page.getByLabel("Your question").fill("today?");
  await page.keyboard.press("Enter");
  await expect(page.getByText("confirmed orders today")).toBeVisible();
});
