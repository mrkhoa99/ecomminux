import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

async function newProduct({ shop }: Person) {
  const { data, error } = await shop.POST("/v1/admin/catalog/products", { body: { name: "Cook book", variants: [{ sku: randomUUID(), values: {} }] } });
  expect(error).toBeUndefined();
  return data?.id ?? "";
}
/** Other tests have countries and classes too, so each test has its own here. */
async function setRates({ shop }: Person, country: string, ...names: string[]) {
  const params = { path: { country } };
  const { data: old } = await shop.GET("/v1/admin/tax/countries/{country}", { params });
  const rates = ["standard", ...names].map((name) => ({ class: name, percent: "5" }));
  const { error } = await shop.PUT("/v1/admin/tax/countries/{country}", { params, body: { rates, ...(old ? { version: old.version } : {}) } });
  expect(error).toBeUndefined();
}
const saved = async ({ shop }: Person, products: string) => (await shop.GET("/v1/admin/tax/products", { params: { query: { products } } })).data?.products;

test("a product gets a tax class, and goes back to the standard one", async ({ page }) => {
  const olga = await owner();
  const id = await newProduct(olga);
  await setRates(olga, "NZ", "books_nz");
  await setRates(olga, "AU");
  await signIn(page, olga, `/catalog/products/${id}`);
  const shown = page.getByRole("definition");
  await expect(shown.getByText("standard", { exact: true })).toBeVisible();
  await expect(page.getByText("so their standard rate counts")).toHaveCount(0);
  await isUsable(page);
  const change = page.getByRole("button", { name: "Change the tax class" });
  const dialog = page.getByRole("dialog");
  await change.click();
  await dialog.getByLabel("Tax class").selectOption("books_nz");
  await isUsable(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(shown.getByText("books_nz", { exact: true })).toBeVisible();
  const others = page.getByText("These countries have no rate for “books_nz” now");
  await expect(others).toContainText("Australia");
  await expect(others).not.toContainText("New Zealand");
  expect(await saved(olga, id)).toEqual([{ product: id, class: "books_nz" }]);
  await change.click();
  await dialog.getByLabel("Tax class").selectOption("standard");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(shown.getByText("standard", { exact: true })).toBeVisible();
  await expect.poll(() => saved(olga, id)).toEqual([]);
});

test("a class that has gone from all countries stays, and cannot be chosen any more", async ({ page }) => {
  const olga = await owner();
  const [first, second] = [await newProduct(olga), await newProduct(olga)];
  await setRates(olga, "FJ", "books_fj", "food_fj");
  await olga.shop.PUT("/v1/admin/tax/products", { body: { class: "books_fj", products: [first] } });
  await signIn(page, olga, `/catalog/products/${second}`);
  const dialog = page.getByRole("dialog");
  await page.getByRole("button", { name: "Change the tax class" }).click();
  await dialog.getByLabel("Tax class").selectOption("food_fj");
  await setRates(olga, "FJ");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByLabel("Tax class")).toHaveAccessibleDescription("No country has a rate for this class");
  await isUsable(page);
  expect(await saved(olga, second)).toEqual([]);
  await page.goto(`/catalog/products/${first}`);
  await expect(page.getByRole("definition").getByText("books_fj", { exact: true })).toBeVisible();
  await expect(page.getByText("These countries have no rate for “books_fj” now")).toContainText("Fiji");
  // Nothing is changed, so nothing is refused.
  await page.getByRole("button", { name: "Change the tax class" }).click();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
  expect(await saved(olga, first)).toEqual([{ product: first, class: "books_fj" }]);
});

test("without the permission, the tax class is only shown", async ({ page }) => {
  const olga = await owner();
  const id = await newProduct(olga);
  await setRates(olga, "WS", "books_ws");
  await signIn(page, await withPermissions("catalog.view", "tax.view"), `/catalog/products/${id}`);
  await expect(page.getByRole("definition").getByText("standard", { exact: true })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Change the tax class" })).toHaveCount(0);
});
