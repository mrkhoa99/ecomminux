import { expect, isUsable, test } from "./check.ts";
import { owner, signIn } from "./people.ts";

test("the list of staff has all pages", async ({ page }) => {
  const olga = await owner();
  const names = Array.from({ length: 55 }, (_, number) => `Person ${number} of ${olga.id}`);
  for (const name of names) {
    const { error } = await olga.shop.POST("/v1/admin/access/staff", {
      body: { name, email: `${olga.id}-${names.indexOf(name)}@example.com`, roles: [] },
    });
    expect(error).toBeUndefined();
  }
  await signIn(page, olga, "/access/staff");
  const last = page.getByRole("cell", { name: names.at(-1) ?? "", exact: true });
  const more = page.getByRole("button", { name: "Show more" });
  await expect(more).toBeVisible();
  await expect(async () => {
    if (await more.isVisible()) await more.click({ timeout: 1_000 });
    await expect(last).toBeVisible({ timeout: 1_000 });
  }).toPass();
  await isUsable(page);
});

test("all components can be used", async ({ page }) => {
  await signIn(page, await owner(), "/components");
  // The browser of the tests is British.
  await expect(page.getByRole("cell", { name: /^24 Dec 2026/ })).toBeVisible();
  await isUsable(page);
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("textbox", { name: "Text" })).toBeFocused();
  await expect(page.getByText("Enter a name")).toBeVisible();
  await page.getByRole("textbox", { name: "Text" }).fill("Mug");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Saved")).toBeVisible();
  const open = page.getByRole("button", { name: "Open the dialog" });
  await open.click();
  await expect(page.getByRole("dialog", { name: "Remove this product?" })).toBeVisible();
  await isUsable(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(open).toBeFocused();
});

test("a small phone is wide enough", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await signIn(page, await owner());
  for (const path of ["/", "/access/staff", "/components"]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    const tooWide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    expect(tooWide, path).toBeLessThanOrEqual(0);
  }
  await page.getByRole("button", { name: "Menu" }).click();
  await page.getByRole("link", { name: "Staff" }).click();
  await expect(page.getByRole("heading", { name: "Staff" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Start" })).toBeHidden();
});

test("dark colours can be read too", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await signIn(page, await owner(), "/components");
  await isUsable(page);
});

test("a shop that does not answer is asked again", async ({ page }) => {
  await signIn(page, await owner());
  await page.route("**/v1/admin/access/staff*", (route) => route.abort());
  await page.getByRole("link", { name: "Staff" }).click();
  await expect(page.getByRole("alert")).toContainText("The shop does not answer", { timeout: 15_000 });
  await page.unroute("**/v1/admin/access/staff*");
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("table")).toBeVisible();
});

test("a change that is sent again after a lost answer has the same key", async ({ page }) => {
  const keys: (string | undefined)[] = [];
  await page.route("**/v1/admin/access/password-resets", async (route) => {
    keys.push(route.request().headers()["idempotency-key"]);
    // The shop does it, and the answer is lost.
    if (keys.length === 1) {
      await route.fetch();
      await route.abort();
    } else await route.continue();
  });
  await page.goto("/forgotten");
  await page.getByLabel("Email address").fill("nobody@example.com");
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("heading", { name: "Look into your emails" })).toBeVisible();
  expect(keys).toHaveLength(2);
  expect(keys[0]).toBeTruthy();
  expect(keys[1]).toBe(keys[0]);
});
