import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

const colours = ["Blue", "Red", "Sand"];

/** A product that is for sale, and has no price. */
async function unpriced({ shop }: Person) {
  const sku = randomUUID().slice(0, 8);
  const variants = colours.map((one) => ({ sku: `${sku}-${one}`, values: { Colour: one } }));
  const { data } = await shop.POST("/v1/admin/catalog/products", { body: { name: "Tea pot", options: [{ name: "Colour", values: colours }], variants } });
  const params = { path: { id: data?.id ?? "" } };
  const { data: known } = await shop.GET("/v1/admin/catalog/products/{id}", { params });
  const { error } = await shop.PUT("/v1/admin/catalog/products/{id}/state", { params, body: { version: known?.version ?? "", state: "active" } });
  expect(error).toBeUndefined();
  return { product: params.path.id, sku, variants: known?.variants.map((one) => one.id) ?? [] };
}
const firstMarket = async ({ shop }: Person) => (await shop.GET("/v1/admin/catalog/markets")).data?.items[0]?.id ?? "";
/** In the order of the variants, and `null` without a price. */
async function saved(person: Person, product: string, market?: string) {
  const id = market ?? (await firstMarket(person));
  const { data } = await person.shop.GET("/v1/admin/pricing/products/{id}/base-prices", { params: { path: { id: product } } });
  return data?.variants.map((one) => one.prices.find((price) => price.market === id)?.price.amount ?? null);
}
const field = (page: Page, sku: string, colour: string) => page.getByLabel(`Price: ${sku}-${colour}, ${colour}`);
const save = (page: Page) => page.getByRole("button", { name: "Save the prices" }).click();

test("a new product gets its prices", async ({ page }) => {
  const olga = await owner();
  const { product, sku } = await unpriced(olga);
  await signIn(page, olga, `/catalog/products/${product}`);
  const prices = page.getByRole("region", { name: "Prices" });
  await expect(prices.getByRole("row", { name: new RegExp(`^${sku}-Blue, Blue No price`) })).toBeVisible();
  await page.getByRole("link", { name: "Set prices" }).click();
  await expect(page.getByRole("heading", { name: "Prices of Tea pot" })).toBeVisible();
  await expect(page.getByText("The prices of this market are without tax.")).toBeVisible();
  await isUsable(page);
  await page.getByLabel("One price for all variants").fill("19.90");
  await page.getByRole("button", { name: "Write it into all fields" }).click();
  await expect(field(page, sku, "Sand")).toHaveValue("19.90");
  // Nothing is saved before the button.
  expect(await saved(olga, product)).toEqual([null, null, null]);
  await field(page, sku, "Red").fill("0.0125");
  await field(page, sku, "Sand").fill("0");
  await save(page);
  await expect(page.getByText("3 prices are saved.")).toBeVisible();
  expect(await saved(olga, product)).toEqual(["19.90", "0.0125", "0.00"]);
  await isUsable(page);
  await save(page);
  await expect(page.getByText("Nothing was different")).toBeVisible();
  await page.getByRole("link", { name: "To the product" }).click();
  await expect(prices.getByRole("row", { name: /-Blue, Blue US\$19\.90/ })).toBeVisible();
  // Free is not the same as no price.
  await expect(prices.getByRole("row", { name: /-Sand, Sand US\$0\.00/ })).toBeVisible();
});

test("what is no price is refused at its line, and stays", async ({ page }) => {
  const olga = await owner();
  const { product, sku } = await unpriced(olga);
  await signIn(page, olga, `/pricing/products/${product}`);
  // Blue is not in the request, so the shop calls red its first line.
  await field(page, sku, "Red").fill("12,50");
  await save(page);
  await expect(field(page, sku, "Red")).toHaveAccessibleDescription(/Enter a price such as 12\.50/);
  await expect(field(page, sku, "Red")).toHaveValue("12,50");
  await expect(field(page, sku, "Blue")).toHaveAttribute("aria-invalid", "false");
  await isUsable(page);
  await field(page, sku, "Red").fill("-1");
  await save(page);
  await expect(field(page, sku, "Red")).toHaveAccessibleDescription("A price cannot be below zero");
  expect(await saved(olga, product)).toEqual([null, null, null]);
});

test("a price is removed only after a word about it, and a change of somebody else stays", async ({ page }) => {
  const olga = await owner();
  const { product, sku, variants: [blue = "", red = ""] } = await unpriced(olga);
  const params = { path: { market: await firstMarket(olga) } };
  const price = (amount: string) => ({ amount, currency: "USD" });
  await olga.shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params, body: { prices: [{ variant: blue, price: price("5.00") }, { variant: red, price: price("6.00") }] } });
  await signIn(page, olga, `/pricing/products/${product}`);
  await expect(page.getByText("loses its price")).toHaveCount(0);
  await field(page, sku, "Blue").fill("");
  await expect(page.getByText("One variant loses its price.")).toBeVisible();
  await isUsable(page);

  const { data } = await olga.shop.GET("/v1/admin/pricing/products/{id}/base-prices", { params: { path: { id: product } } });
  const version = data?.variants[0]?.prices[0]?.version ?? "";
  await olga.shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params, body: { prices: [{ variant: blue, price: price("5.50"), version }] } });
  await save(page);
  await expect(page.getByText("Somebody has changed a price")).toBeVisible();
  expect(await saved(olga, product)).toEqual(["5.50", "6.00", null]);
  await page.getByRole("button", { name: "Load the prices again" }).click();
  await expect(field(page, sku, "Blue")).toHaveValue("5.50");
  await field(page, sku, "Blue").fill("");
  // The shop does it, and nobody hears of it.
  await page.route("**/base-prices", async (route) => {
    if (route.request().method() !== "PUT") return route.fallback();
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  await save(page);
  await expect(page.getByRole("alert")).toBeVisible();
  await save(page);
  await expect(page.getByText("One price is saved.")).toBeVisible();
  expect(await saved(olga, product)).toEqual([null, "6.00", null]);
});

test("each market has its own prices and currency", async ({ page }) => {
  const olga = await owner();
  const { product, sku } = await unpriced(olga);
  const name = `Europe ${sku}`;
  const { data: europe, error } = await olga.shop.POST("/v1/admin/catalog/markets", { body: { code: `eu_${sku}`, name, currency: "EUR" } });
  expect(error).toBeUndefined();
  await signIn(page, olga, `/pricing/products/${product}`);
  await page.getByLabel("Market").selectOption(name);
  await page.getByRole("button", { name: "Show" }).click();
  await expect(page.getByRole("columnheader", { name: "Price in EUR" })).toBeVisible();
  await field(page, sku, "Blue").fill("17.90");
  await save(page);
  await expect(page.getByText("One price is saved.")).toBeVisible();
  expect(await saved(olga, product, europe?.id)).toEqual(["17.90", null, null]);
  expect(await saved(olga, product)).toEqual([null, null, null]);
});

test("missing prices are found, and gone when they are set", async ({ page }) => {
  const olga = await owner();
  const { product, sku } = await unpriced(olga);
  const market = await firstMarket(olga);
  await signIn(page, olga, `/pricing/missing?market=${market}`);
  const line = (colour: string) => page.getByRole("link", { name: `${sku}-${colour}` });
  const find = async () => {
    await expect(page.getByRole("table")).toBeVisible();
    // The other tests have products without a price too.
    while (await page.getByRole("button", { name: "Show more" }).isVisible()) await page.getByRole("button", { name: "Show more" }).click();
  };
  await find();
  await expect(line("Blue")).toBeVisible();
  await isUsable(page);
  await line("Blue").click();
  await expect(page).toHaveURL(new RegExp(`/pricing/products/${product}\\?market=`));
  await field(page, sku, "Blue").fill("5");
  await save(page);
  await expect(page.getByText("One price is saved.")).toBeVisible();
  await page.goto(`/pricing/missing?market=${market}`);
  await find();
  await expect(line("Red")).toBeVisible();
  await expect(line("Blue")).toHaveCount(0);
});

test("each page and button needs its permission", async ({ page, browser }) => {
  const olga = await owner();
  const { product } = await unpriced(olga);
  await signIn(page, await withPermissions("catalog.view", "pricing.view"), `/catalog/products/${product}`);
  await expect(page.getByRole("heading", { name: "Prices" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("link", { name: "Set prices" })).toHaveCount(0);
  await page.goto(`/pricing/products/${product}`);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  const other = await browser.newPage();
  await signIn(other, await withPermissions("catalog.view"), `/catalog/products/${product}`);
  await expect(other.getByRole("heading", { name: "Tea pot" })).toBeVisible();
  await other.waitForLoadState("networkidle");
  await expect(other.getByRole("heading", { name: "Prices" })).toHaveCount(0);
  await expect(other.getByRole("link", { name: "Missing prices" })).toHaveCount(0);
  await other.close();
});
