import { expect, isUsable, test } from "../../../tests/check.ts";
import { newMarket } from "../../../tests/market.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";

test("a method is added with prices by weight, and changed", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga, ["GR", "CY"]);
  const saved = async () => (await olga.shop.GET("/v1/admin/shipping/methods", { params: { query: { market: market.id } } })).data?.items ?? [];
  await signIn(page, olga, market.page);
  await expect(page.getByText("this market offers no shipping method")).toBeVisible();
  await page.getByRole("link", { name: "Add a shipping method" }).click();
  await expect(page.getByRole("heading", { name: `A new shipping method in Market ${market.code}` })).toBeVisible();
  await page.getByLabel("Name").fill("Standard");
  await page.getByLabel("Code", { exact: true }).fill("standard");
  const line = (number: number) => page.getByRole("group", { name: `Price ${number}` });
  await line(1).getByLabel("Up to, in grams").fill("1 kg");
  await line(1).getByLabel("Price in EUR").fill("4,90");
  await page.getByLabel("Not for these postcodes").fill("20, ??");
  await page.getByRole("button", { name: "Add a shipping method" }).click();
  // The shop cannot read the amount, so it looks at the rest later.
  await expect(line(1).getByLabel("Price in EUR")).toHaveAccessibleDescription(/This value is not valid/);
  await line(1).getByLabel("Price in EUR").fill("4.90");
  await page.getByRole("button", { name: "Add a shipping method" }).click();
  await expect(line(1).getByLabel("Up to, in grams")).toHaveAccessibleDescription(/Enter grams up to/);
  await expect(page.getByLabel("Not for these postcodes")).toHaveAccessibleDescription(/\?\?: Enter 1 to 12 letters and digits/);
  await isUsable(page);
  expect(await saved()).toEqual([]);
  await line(1).getByLabel("Up to, in grams").fill("1000");
  await page.getByLabel("Not for these postcodes").fill("20, 85 1");
  await page.getByRole("button", { name: "Add a price" }).click();
  await line(2).getByLabel("Price in EUR").fill("7.90");
  await page.getByLabel("Free from, in EUR").fill("50");
  await page.getByLabel("Greece").check();
  await isUsable(page);
  await page.getByRole("button", { name: "Add a shipping method" }).click();
  await expect(page.getByRole("row", { name: /^Standard Greece, not 20, 851 up to 1,000 g €4\.90, €7\.90, free from €50\.00 Offered/ })).toBeVisible();
  await isUsable(page);
  const eur = (amount: string) => ({ amount, currency: "EUR" });
  expect(await saved()).toMatchObject([{ code: "standard", active: true, countries: ["GR"], not_postcodes: ["20", "851"], free_from: eur("50.00"), rates: [{ up_to: 1000, price: eur("4.90") }, { up_to: null, price: eur("7.90") }] }]);

  await page.getByRole("link", { name: "Standard" }).click();
  await page.getByRole("button", { name: "Remove price 1" }).click();
  await page.getByLabel("Offer it to buyers").uncheck();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("row", { name: /^Standard .* Not offered/ })).toBeVisible();
  await expect(page.getByText("this market offers no shipping method")).toBeVisible();
  expect(await saved()).toMatchObject([{ active: false, countries: ["GR"], free_from: eur("50.00"), rates: [{ up_to: null, price: eur("7.90") }] }]);
});

test("a change of somebody else is not lost", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const rates = [{ price: { amount: "5.00", currency: "EUR" } }];
  const { data } = await olga.shop.POST("/v1/admin/shipping/methods", { body: { market: market.id, code: "a", name: "Before", rates } });
  await signIn(page, olga, `/shipping/methods/${data?.id}`);
  await page.getByLabel("Name").fill("Mine");
  await olga.shop.PUT("/v1/admin/shipping/methods/{id}", { params: { path: { id: data?.id ?? "" } }, body: { version: data?.version ?? "", name: "Theirs", rates } });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Somebody has changed it")).toBeVisible();
  await page.getByRole("button", { name: "Load it again" }).click();
  await expect(page.getByLabel("Name")).toHaveValue("Theirs");
});

test("without the permission, methods are only shown", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const { data } = await olga.shop.POST("/v1/admin/shipping/methods", { body: { market: market.id, code: "a", name: "Courier", rates: [{ price: { amount: "5.00", currency: "EUR" } }] } });
  await signIn(page, await withPermissions("catalog.view", "shipping.view"), market.page);
  await expect(page.getByRole("cell", { name: "Courier" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Courier" })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Add a shipping method" })).toHaveCount(0);
  await page.goto(`/shipping/methods/${data?.id}`);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
});
