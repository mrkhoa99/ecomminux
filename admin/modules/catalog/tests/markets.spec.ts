import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

const newCode = () => `m_${randomUUID().slice(0, 8)}`;
const all = async ({ shop }: Person) => (await shop.GET("/v1/admin/catalog/markets", { params: { query: { limit: 100 } } })).data?.items ?? [];
const saved = async (person: Person, code: string) => (await all(person)).find((one) => one.code === code);
async function market({ shop }: Person, body: { countries?: string[] } = {}) {
  const code = newCode();
  const { data, error } = await shop.POST("/v1/admin/catalog/markets", { body: { code, name: `Market ${code}`, currency: "EUR", ...body } });
  expect(error).toBeUndefined();
  return { code, id: data?.id ?? "", version: data?.version ?? "" };
}
const save = (page: Page) => page.getByRole("button", { name: "Save", exact: true }).click();

test("a market is added with its countries, and changed", async ({ page }) => {
  const olga = await owner();
  const code = newCode();
  await signIn(page, olga, "/catalog/markets");
  await expect(page.getByRole("row", { name: /^Default default USD All countries that no other market has/ })).toBeVisible();
  await isUsable(page);
  await page.getByRole("link", { name: "Add a market" }).click();
  await page.getByLabel("Name").fill("Alps");
  await page.getByLabel("Code", { exact: true }).fill(code);
  await page.getByLabel("Currency").fill("chf");
  await page.getByLabel("Countries", { exact: true }).fill("ch, li");
  await expect(page.getByText("Switzerland, Liechtenstein")).toBeVisible();
  await page.getByLabel("Time zone").selectOption("Europe/Zurich");
  await isUsable(page);
  await page.getByRole("button", { name: "Add a market" }).click();
  await expect(page.getByRole("heading", { name: "Alps", level: 1 })).toBeVisible();
  await isUsable(page);
  expect(await saved(olga, code)).toMatchObject({ name: "Alps", currency: "CHF", countries: ["CH", "LI"], time_zone: "Europe/Zurich", open: false, rest: false, offers_all: true });
  await page.getByLabel("Name").fill("The Alps");
  await page.getByLabel("Sell all products here").uncheck();
  await save(page);
  await expect(page.getByText("The market is saved.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "The Alps", level: 1 })).toBeVisible();
  expect(await saved(olga, code)).toMatchObject({ name: "The Alps", offers_all: false, countries: ["CH", "LI"] });
});

test("what the shop refuses is at its field, and nothing is saved", async ({ page }) => {
  const olga = await owner();
  await market(olga, { countries: ["NO"] });
  const { code, id } = await market(olga, { countries: ["SE"] });
  await signIn(page, olga, `/catalog/markets/${id}`);
  await page.getByLabel("Currency").fill("euros");
  await save(page);
  await expect(page.getByLabel("Currency")).toHaveAccessibleDescription(/Enter the three letters of a currency/);
  await page.getByLabel("Currency").fill("SEK");
  await page.getByLabel("Countries", { exact: true }).fill("SE, NO, XX");
  await save(page);
  const countries = page.getByLabel("Countries", { exact: true });
  await expect(countries).toHaveAccessibleDescription(/NO: Another market has this country\. XX: Enter a country code/);
  await expect(countries).toHaveValue("SE, NO, XX");
  await isUsable(page);
  await page.getByLabel("All countries that no other market has").check();
  await save(page);
  await expect(page.getByLabel("All countries that no other market has")).toHaveAccessibleDescription("Another market has all other countries");
  expect(await saved(olga, code)).toMatchObject({ currency: "EUR", countries: ["SE"], rest: false });
});

test("the currency stays as soon as something has a price", async ({ page }) => {
  const olga = await owner();
  const { code, id } = await market(olga);
  const { data } = await olga.shop.POST("/v1/admin/catalog/products", { body: { name: "Bowl", variants: [{ sku: randomUUID(), values: {} }] } });
  const { data: bowl } = await olga.shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id: data?.id ?? "" } } });
  const prices = [{ variant: bowl?.variants[0]?.id ?? "", price: { amount: "5.00", currency: "EUR" } }];
  expect((await olga.shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params: { path: { market: id } }, body: { prices } })).error).toBeUndefined();
  await signIn(page, olga, `/catalog/markets/${id}`);
  await page.getByLabel("Currency").fill("USD");
  await save(page);
  await expect(page.getByLabel("Currency")).toHaveAccessibleDescription(/This market has prices already/);
  expect(await saved(olga, code)).toMatchObject({ currency: "EUR" });
});

test("a channel is added and opened, then the market, and shoppers are let in", async ({ page }) => {
  const olga = await owner();
  const { code, id } = await market(olga);
  const isOpen = async () => (await olga.shop.GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel: code } } })).response.ok;
  await signIn(page, olga, `/catalog/markets/${id}`);
  await expect(page.getByText("There is no channel yet.")).toBeVisible();
  await page.getByRole("button", { name: "Add a channel" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Website");
  await dialog.getByLabel("Code").fill("Not A Code");
  await dialog.getByRole("button", { name: "Add a channel" }).click();
  await expect(dialog.getByLabel("Code")).toHaveAccessibleDescription(/Enter 1 to 40 lowercase letters/);
  await isUsable(page);
  await dialog.getByLabel("Code").fill(code);
  await dialog.getByRole("button", { name: "Add a channel" }).click();
  await expect(page.getByRole("row", { name: /^Website .* The one of the market Closed/ })).toBeVisible();
  await page.getByRole("button", { name: "Change Website" }).click();
  await dialog.getByLabel("Time zone").selectOption("Europe/Paris");
  await dialog.getByLabel("Open").check();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("row", { name: /^Website .* Europe\/Paris Open/ })).toBeVisible();
  expect(await isOpen()).toBe(false);

  // What somebody is writing survives it, and can be saved after it.
  await page.getByLabel("Name").fill("Written before");
  await page.getByRole("button", { name: "Open the market" }).click();
  await expect(dialog.getByText("Look first at its prices")).toBeVisible();
  await isUsable(page);
  await dialog.getByRole("button", { name: "Go back" }).click();
  expect((await saved(olga, code))?.open).toBe(false);
  await page.getByRole("button", { name: "Open the market" }).click();
  await dialog.getByRole("button", { name: "Open the market" }).click();
  await expect(page.getByRole("button", { name: "Close the market" })).toBeVisible();
  expect(await isOpen()).toBe(true);
  await expect(page.getByLabel("Name")).toHaveValue("Written before");
  await save(page);
  await expect(page.getByText("The market is saved.")).toBeVisible();
  expect(await saved(olga, code)).toMatchObject({ name: "Written before", open: true });
  await page.getByRole("button", { name: "Close the market" }).click();
  await dialog.getByRole("button", { name: "Close the market" }).click();
  await expect(page.getByRole("button", { name: "Open the market" })).toBeVisible();
  expect(await isOpen()).toBe(false);
});

test("a change of somebody else is not lost", async ({ page }) => {
  const olga = await owner();
  const { code, id, version } = await market(olga);
  await signIn(page, olga, `/catalog/markets/${id}`);
  await page.getByLabel("Name").fill("Mine");
  await olga.shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id } }, body: { version, name: "Theirs" } });
  await save(page);
  await expect(page.getByText("Somebody has changed it")).toBeVisible();
  expect(await saved(olga, code)).toMatchObject({ name: "Theirs" });
  await page.getByRole("button", { name: "Load it again" }).click();
  await expect(page.getByLabel("Name")).toHaveValue("Theirs");
});

test("without the permission, a market is only shown", async ({ page }) => {
  const olga = await owner();
  const { id } = await market(olga);
  await signIn(page, await withPermissions("catalog.view"), `/catalog/markets/${id}`);
  await expect(page.getByLabel("Name")).toBeDisabled();
  await page.waitForLoadState("networkidle");
  for (const name of ["Open the market", "Add a channel", "Save"]) await expect(page.getByRole("button", { name })).toHaveCount(0);
  // The parts of other modules have permissions of their own.
  for (const name of ["Prices", "Locations"]) await expect(page.getByRole("heading", { name })).toHaveCount(0);
  await page.goto("/catalog/markets/new");
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
});
