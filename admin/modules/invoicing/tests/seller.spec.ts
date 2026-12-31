import { expect, isUsable, test } from "../../../tests/check.ts";
import { newMarket } from "../../../tests/market.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";

test("the company is entered and changed", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const saved = async () => (await olga.shop.GET("/v1/admin/invoicing/markets/{market}/seller", { params: { path: { market: market.id } } })).data;
  await signIn(page, olga, market.page);
  await expect(page.getByText("Orders of this market get no invoice")).toBeVisible();
  await page.getByRole("button", { name: "Enter the seller" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("every confirmed order of this market without an invoice gets one")).toBeVisible();
  const prefix = market.code.replace("_", "-");
  const values = { Company: "Shirts Ltd", "Street and number": "2 Port Street", City: "Lyon", Country: "fr", "Tax number": `FR${market.code}`, "Numbers of invoices begin with": "INV-1", "Numbers of credit notes begin with": `C${prefix}-` };
  for (const [label, value] of Object.entries(values)) await dialog.getByLabel(label).fill(value);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByLabel("Numbers of invoices begin with")).toHaveAccessibleDescription(/no digit at the end/);
  await isUsable(page);
  expect(await saved()).toBeUndefined();
  await dialog.getByLabel("Numbers of invoices begin with").fill(`I${prefix}-`);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Shirts Ltd")).toBeVisible();
  await expect(page.getByText("Orders of this market get no invoice")).toHaveCount(0);
  expect(await saved()).toMatchObject({ name: "Shirts Ltd", country: "FR", postcode: null, invoice_prefix: `I${prefix}-` });
  await page.getByRole("button", { name: "Change the seller" }).click();
  await dialog.getByLabel("Postcode").fill("69001");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("69001 Lyon")).toBeVisible();
  expect(await saved()).toMatchObject({ name: "Shirts Ltd", postcode: "69001", tax_number: `FR${market.code}` });
});

test("without the permission, the seller is only shown", async ({ page }) => {
  const market = await newMarket(await owner());
  await signIn(page, await withPermissions("catalog.view", "invoicing.view"), market.page);
  await expect(page.getByText("Orders of this market get no invoice")).toBeVisible();
  await expect(page.getByRole("button", { name: "Enter the seller" })).toHaveCount(0);
});
