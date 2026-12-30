/** The example of an app of one's own. `sign-in.spec.ts` runs with it too. */
import { expect, isUsable, test } from "./check.ts";
import { owner, signIn } from "./people.ts";

test.use({ baseURL: "http://127.0.0.1:4102" });

test("its list has pages, a filter, and says what is wrong", async ({ page }) => {
  const olga = await owner();
  const mark = olga.id.slice(-8);
  for (let number = 0; number < 51; number++) {
    const body = { name: `Lamp ${mark} ${number}`, options: [], variants: [{ sku: `${mark}-${number}`, values: {} }] };
    const { error } = await olga.shop.POST("/v1/admin/catalog/products", { body });
    expect(error).toBeUndefined();
  }
  await signIn(page, olga, "/products");
  await expect(page).toHaveTitle("Products · Own app");
  await page.getByLabel("Name", { exact: true }).fill(`Lamp ${mark}`);
  await page.keyboard.press("Enter");
  const lines = page.getByRole("cell", { name: `Lamp ${mark}` });
  await expect(lines).toHaveCount(50);
  await page.getByRole("button", { name: "Show more" }).click();
  await expect(lines).toHaveCount(51);
  await isUsable(page);

  await page.route("**/v1/admin/catalog/products*", (route) => route.abort());
  await page.getByLabel("Name", { exact: true }).fill("Sofa");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("The shop does not answer", { timeout: 15_000 });
});

test("it fits on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await signIn(page, await owner(), "/products");
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
});
