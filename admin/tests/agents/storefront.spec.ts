import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../check.ts";
import { owner } from "../people.ts";
import { speakable } from "./speaking.ts";

const cart = (page: Page) => page.locator(".cart-count");
const answered = (page: Page) => expect(page.locator("ol[aria-busy=false]")).toBeVisible();
async function say(page: Page, text: string) {
  await page.getByLabel("Your message").fill(text);
  await page.keyboard.press("Enter");
  await expect(page.locator(".question").last()).toHaveText(text);
  await answered(page);
}

test("a shopper looks at a product, and chooses a colour", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("main").getByRole("link")).toHaveCount(2);
  await expect(page.getByText("Scripted preview")).toBeVisible();
  await isUsable(page);
  await page.getByRole("main").getByRole("link", { name: /Stoneware mug/ }).click();
  await expect(page.getByRole("heading", { name: "Stoneware mug" })).toBeVisible();
  await expect(page.getByText("$24.00")).toBeVisible();
  await page.getByRole("radio", { name: "Sand" }).check();
  await page.getByRole("button", { name: "Add to cart" }).click();
  await expect(page.getByText("It is in your cart.")).toBeVisible();
  await expect(cart(page)).toHaveText("1 piece in your cart");
  await isUsable(page);
  // The agent knows the same cart.
  await say(page, "Deliver to 10001");
  await expect(page.locator(".totals").last()).toContainText("1 × Stoneware mug");
  await expect(page.locator(".totals").last()).toContainText("Sand");
  await page.goto("/products/999999");
  await expect(page.getByText("404")).toBeVisible();
});

test("a shopper talks, and only the click orders", async ({ page }) => {
  await page.goto("/");
  await say(page, "I need a mug as a gift under 40 dollars");
  await expect(page.locator(".found").getByRole("link")).toHaveCount(1);
  await say(page, "I take two of the stoneware mug in blue");
  await expect(cart(page)).toHaveText("2 pieces in your cart");
  await say(page, "To the United States, 10001");
  // 48.00, 5.00 for the delivery, and 10 percent tax.
  const button = page.getByRole("button", { name: "Place order for $58.30" });
  await expect(button).toBeVisible();
  await expect(page.locator(".totals").last()).toContainText("Blue");
  await isUsable(page);
  const olga = await owner();
  const email = `${crypto.randomUUID()}@example.com`;
  const orders = async () => (await olga.shop.GET("/v1/admin/sales/orders", { params: { query: { find: email } } })).data?.items ?? [];
  // Nothing is sent without the address.
  await button.click();
  expect(await orders()).toHaveLength(0);
  for (const [label, text] of [["Name", "Grace Example"], ["Email address", email], ["Street", "1 Long Road"], ["City", "New York"]] as const) {
    await page.getByLabel(label, { exact: true }).fill(text);
  }
  await button.dblclick();
  await expect(page.getByText("your order is confirmed")).toBeVisible();
  const [order, ...more] = await orders();
  expect(more).toEqual([]);
  expect(order?.total.amount).toBe("58.30");
  await expect(page.getByText(`Its number is ${order?.number}`)).toBeVisible();
  await expect(cart(page)).toHaveText("0 pieces in your cart");
  await isUsable(page);
});

test("an older version of an order cannot be placed", async ({ page }) => {
  await page.goto("/");
  await say(page, "Add the dinner plate to my cart");
  await say(page, "To the United States, 10001");
  await expect(page.getByRole("button", { name: "Place order" })).toHaveCount(1);
  await say(page, "Add the stoneware mug to my cart");
  await expect(page.getByText("There is a newer version of this order.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Place order" })).toHaveCount(0);
});

test("without the agent, the shop still sells", async ({ page }) => {
  await page.route("**/agent/**", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByText("You can still order on the pages of the shop.")).toBeVisible({ timeout: 15_000 });
  await page.getByRole("main").getByRole("link", { name: /Dinner plate/ }).click();
  await page.getByRole("button", { name: "Add to cart" }).click();
  await expect(cart(page)).toHaveText("1 piece in your cart");
});

test("a phone and the keyboard are enough", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("/");
  const isWide = () => page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
  expect(await isWide()).toBe(false);
  const open = page.getByRole("button", { name: "Ask our agent" });
  await open.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Your message")).toBeVisible();
  await isUsable(page);
  await say(page, "Add the dinner plate to my cart");
  await say(page, "To the United States, 10001");
  await expect(page.getByRole("button", { name: "Place order" })).toBeVisible();
  expect(await isWide()).toBe(false);
  await isUsable(page);
  await page.getByRole("button", { name: "Close" }).click();
  await expect(page.getByLabel("Your message")).toBeHidden();
});

test("a shopper speaks, and sees the words before they are sent", async ({ page }) => {
  await speakable(page, "Show me your mugs");
  await page.goto("/");
  await page.getByRole("button", { name: "Speak" }).click();
  await expect(page.locator(".hearing")).toHaveText("Show me");
  await isUsable(page);
  await expect(page.locator(".question")).toHaveText("Show me your mugs");
  await expect(page.locator(".found").getByRole("link", { name: /Stoneware mug/ })).toBeVisible();
  await expect(page.locator(".hearing")).toHaveCount(0);
});
