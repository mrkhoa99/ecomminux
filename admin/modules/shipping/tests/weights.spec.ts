import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { newMarket } from "../../../tests/market.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

const colours = ["Blue", "Red", "Sand"];

async function product({ shop }: Person, deliveries: (string | undefined)[] = [undefined, undefined, undefined]) {
  const sku = randomUUID().slice(0, 8);
  const chosen = colours.slice(0, deliveries.length);
  const variants = chosen.map((one, place) => ({ sku: `${sku}-${one}`, values: { Colour: one }, ...(deliveries[place] ? { delivery: deliveries[place] } : {}) }));
  const { data, error } = await shop.POST("/v1/admin/catalog/products", { body: { name: "Tea pot", options: [{ name: "Colour", values: chosen }], variants } });
  expect(error).toBeUndefined();
  const id = data?.id ?? "";
  const { data: known } = await shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } });
  return { id, sku, variants: known?.variants.map((one) => one.id) ?? [] };
}
/** In the order of the variants, and `null` without a weight. */
async function saved({ shop }: Person, variants: string[]) {
  const { data } = await shop.GET("/v1/admin/shipping/weights", { params: { query: { variants: variants.join(",") } } });
  return variants.map((id) => data?.weights.find((one) => one.variant === id)?.grams ?? null);
}

test("a product gets its weights, and then a method with prices by weight", async ({ page }) => {
  const olga = await owner();
  const { id, sku, variants } = await product(olga);
  const market = await newMarket(olga, ["SI"]);
  const eur = (amount: string) => ({ amount, currency: "EUR" });
  await olga.shop.POST("/v1/admin/shipping/methods", { body: { market: market.id, code: "a", name: "A", active: true, rates: [{ up_to: 1000, price: eur("4.00") }] } });
  const offered = async () => {
    const query = { lines: `${variants[1]}:2`, country: "SI", postcode: "1000" };
    const { data } = await olga.shop.GET("/v1/admin/shipping/markets/{market}/rates", { params: { path: { market: market.id }, query } });
    return [data?.methods.map((one) => one.code), data?.others.map((one) => one.reason)];
  };
  expect(await offered()).toEqual([[], ["weight_missing"]]);
  await signIn(page, olga, `/catalog/products/${id}`);
  const weights = page.getByRole("region", { name: "Weight", exact: true });
  await expect(weights.getByRole("row", { name: `${sku}-Blue, Blue No weight` })).toBeVisible();
  await expect(page.getByText("Some variants have no weight.")).toBeVisible();
  await isUsable(page);
  await page.getByRole("link", { name: "Set the weight" }).click();
  await expect(page.getByRole("heading", { name: "Weight of Tea pot" })).toBeVisible();
  const field = (colour: string) => page.getByLabel(`Weight: ${sku}-${colour}, ${colour}`);
  await page.getByLabel("One weight for all variants").fill("450");
  await page.getByRole("button", { name: "Write it into all fields" }).click();
  for (const one of colours) await expect(field(one)).toHaveValue("450");
  await field("Sand").fill("1.5 kg");
  await isUsable(page);
  await page.getByRole("button", { name: "Save the weights" }).click();
  await expect(field("Sand")).toHaveAccessibleDescription("Enter 1 to 1000000000 grams");
  await expect(field("Sand")).toBeFocused();
  await expect(field("Sand")).toHaveValue("1.5 kg");
  await isUsable(page);
  expect(await saved(olga, variants)).toEqual([null, null, null]);
  await field("Sand").fill("1500");
  await page.getByRole("button", { name: "Save the weights" }).click();
  await expect(page.getByText("3 weights are saved.")).toBeVisible();
  expect(await saved(olga, variants)).toEqual([450, 450, 1500]);
  expect(await offered()).toEqual([["a"], []]);
  await page.getByRole("link", { name: "To the product" }).click();
  await expect(weights.getByRole("row", { name: `${sku}-Sand, Sand 1,500 g` })).toBeVisible();
  await expect(page.getByText("Some variants have no weight.")).toHaveCount(0);
});

test("an empty field takes the weight away, and the weights of others stay", async ({ page }) => {
  const olga = await owner();
  const { id, sku, variants } = await product(olga);
  const [blue = "", red = ""] = variants;
  const set = (variant: string, grams: number) => olga.shop.PUT("/v1/admin/shipping/weights", { body: { weights: [{ variant, grams }] } });
  await set(blue, 300);
  await signIn(page, olga, `/shipping/products/${id}`);
  await expect(page.getByLabel(`Weight: ${sku}-Blue, Blue`)).toHaveValue("300");
  // Somebody else sets another one meanwhile.
  await set(red, 700);
  await page.getByLabel(`Weight: ${sku}-Blue, Blue`).fill(" ");
  await expect(page.getByText("One variant loses its weight.")).toBeVisible();
  await page.getByRole("button", { name: "Save the weights" }).click();
  await expect(page.getByText("One weight is saved.")).toBeVisible();
  await expect(page.getByLabel(`Weight: ${sku}-Red, Red`)).toHaveValue("700");
  await expect(page.getByRole("row", { name: `${sku}-Blue, Blue No weight` })).toBeVisible();
  expect(await saved(olga, variants)).toEqual([null, 700, null]);
  await page.getByRole("button", { name: "Save the weights" }).click();
  await expect(page.getByText("Nothing was different")).toBeVisible();
});

test("what is not shipped needs no weight", async ({ page }) => {
  const olga = await owner();
  const { data } = await olga.shop.GET("/v1/admin/catalog/delivery-kinds");
  const [other] = data?.items.filter((one) => !one.shipped) ?? [];
  const mixed = await product(olga, [undefined, other?.name]);
  const only = await product(olga, [other?.name]);
  expect(other).toBeDefined();
  await signIn(page, olga, `/catalog/products/${mixed.id}`);
  await expect(page.getByRole("row", { name: `${mixed.sku}-Red, Red Is not shipped` })).toBeVisible();
  await page.getByRole("link", { name: "Set the weight" }).click();
  await expect(page.getByLabel(/^Weight: /)).toHaveCount(1);
  await page.goto(`/catalog/products/${only.id}`);
  await expect(page.getByText("Nothing of this product is shipped")).toBeVisible();
  await expect(page.getByRole("link", { name: "Set the weight" })).toHaveCount(0);
});

test("without the permission, weights are only shown, or not at all", async ({ page }) => {
  const olga = await owner();
  const { id, sku } = await product(olga);
  await signIn(page, await withPermissions("catalog.view", "shipping.view"), `/catalog/products/${id}`);
  await expect(page.getByRole("row", { name: `${sku}-Blue, Blue No weight` })).toBeVisible();
  await expect(page.getByRole("link", { name: "Set the weight" })).toHaveCount(0);
  await page.goto(`/shipping/products/${id}`);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  await page.evaluate(() => localStorage.clear());
  await signIn(page, await withPermissions("catalog.view"), `/catalog/products/${id}`);
  await expect(page.getByRole("heading", { name: "Tea pot" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  for (const name of ["Weight", "Tax"]) await expect(page.getByRole("heading", { name })).toHaveCount(0);
});
