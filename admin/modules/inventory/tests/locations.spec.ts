import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";

test("locations are added and renamed, and a market uses them in the chosen order", async ({ page }) => {
  const olga = await owner();
  const code = `l_${randomUUID().slice(0, 8)}`;
  const { data: market } = await olga.shop.POST("/v1/admin/catalog/markets", { body: { code, name: `Market ${code}`, currency: "EUR" } });
  const path = { market: market?.id ?? "" };
  const chosen = async () => (await olga.shop.GET("/v1/admin/inventory/markets/{market}/locations", { params: { path } })).data;
  await signIn(page, olga, "/inventory/locations");
  const dialog = page.getByRole("dialog");
  const add = async (name: string, own: string) => {
    await page.getByRole("button", { name: "Add a location" }).click();
    await dialog.getByLabel("Name").fill(name);
    await dialog.getByLabel("Code").fill(own);
    await dialog.getByRole("button", { name: "Add a location" }).click();
  };
  await add(`North ${code}`, `${code}_n`);
  await expect(page.getByRole("row", { name: `North ${code} ${code}_n` })).toBeVisible();
  await add(`South ${code}`, `${code}_n`);
  await expect(dialog.getByLabel("Code")).toHaveAccessibleDescription(/Another location has this code/);
  await isUsable(page);
  await dialog.getByLabel("Code").fill(`${code}_s`);
  await dialog.getByRole("button", { name: "Add a location" }).click();
  await page.getByRole("button", { name: `Rename South ${code}` }).click();
  await dialog.getByLabel("Name").fill(`Store ${code}`);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("row", { name: `Store ${code} ${code}_s` })).toBeVisible();
  await isUsable(page);

  await page.goto(`/catalog/markets/${path.market}`);
  await expect(page.getByText("Nothing with stock can be sold in this market")).toBeVisible();
  await page.getByRole("button", { name: "Choose the locations" }).click();
  await dialog.getByLabel("Choice 1").selectOption(`Store ${code}`);
  await dialog.getByLabel("Choice 2").selectOption(`Store ${code}`);
  // An empty first choice does not move the problem to another field.
  await dialog.getByLabel("Choice 1").selectOption("None");
  await dialog.getByLabel("Choice 3").selectOption(`Store ${code}`);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByLabel("Choice 3")).toHaveAccessibleDescription("Name each location once");
  await isUsable(page);
  await dialog.getByLabel("Choice 3").selectOption(`North ${code}`);
  await dialog.getByRole("button", { name: "Save" }).click();
  const places = page.getByRole("region", { name: "Locations" }).or(page.locator("section", { has: page.getByRole("heading", { name: "Locations" }) }));
  await expect(places.getByRole("listitem")).toHaveText([`Store ${code}`, `North ${code}`]);
  await isUsable(page);
  const { data } = await olga.shop.GET("/v1/admin/inventory/locations", { params: { query: { limit: 100 } } });
  const idOf = (own: string) => data?.items.find((one) => one.code === own)?.id ?? "";
  const [north, store] = [idOf(`${code}_n`), idOf(`${code}_s`)];
  expect((await chosen())?.locations).toEqual([store, north]);

  // Somebody else is faster.
  await page.getByRole("button", { name: "Choose the locations" }).click();
  await dialog.getByLabel("Choice 2").selectOption("None");
  await olga.shop.PUT("/v1/admin/inventory/markets/{market}/locations", { params: { path }, body: { locations: [north], version: (await chosen())?.version ?? null } });
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  expect((await chosen())?.locations).toEqual([north]);
});

test("without the permission, locations are only shown", async ({ page }) => {
  await signIn(page, await withPermissions("inventory.view", "catalog.view"), "/inventory/locations");
  await expect(page.getByRole("heading", { name: "Locations" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Add a location" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Rename/ })).toHaveCount(0);
  await page.getByRole("link", { name: "Markets" }).click();
  await page.getByRole("link", { name: "Default" }).click();
  await expect(page.getByRole("heading", { name: "Locations" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Choose the locations" })).toHaveCount(0);
});
