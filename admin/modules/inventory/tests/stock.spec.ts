import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, idOf, sell } from "../../../tests/selling.ts";

/** A product that nobody has counted. */
async function uncounted({ shop }: Person, colours = ["Blue", "Red", "Sand"]) {
  const sku = randomUUID().slice(0, 8);
  const variants = colours.map((one) => ({ sku: `${sku}-${one}`, values: { Colour: one } }));
  const { data } = await shop.POST("/v1/admin/catalog/products", { body: { name: "Tea pot", options: [{ name: "Colour", values: colours }], variants } });
  const product = data?.id ?? "";
  const { data: known } = await shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id: product } } });
  return { product, sku, variants: known?.variants.map((one) => one.id) ?? [] };
}
async function mainPlace({ shop }: Person) {
  const { data } = await shop.GET("/v1/admin/inventory/locations");
  return data?.items.find((one) => one.code === "main")?.id ?? "";
}
async function productOf({ shop }: Person, sku: string) {
  return (await shop.GET("/v1/admin/catalog/products", { params: { query: { sku } } })).data?.items[0]?.id ?? "";
}
const historyOf = async ({ shop }: Person, variant: string) => (await shop.GET("/v1/admin/inventory/variants/{variant}/changes", { params: { path: { variant } } })).data?.items ?? [];
async function add(person: Person, variant: string, change: number) {
  const params = { path: { id: await mainPlace(person) } };
  const { error } = await person.shop.POST("/v1/admin/inventory/locations/{id}/changes", { params, body: { changes: [{ variant, change }], reason: "other" } });
  expect(error).toBeUndefined();
}
const levels = (page: Page) => page.getByRole("region", { name: "Stock", exact: true });
const atMain = (page: Page) => levels(page).getByRole("row", { name: /^Main/ });

test("staff see what is there, what orders hold, and what is left", async ({ page }) => {
  const olga = await owner();
  const mug = await sell(olga.shop, "Blue mug", "12.50", ["Blue"]);
  const order = await idOf(olga.shop, await buy([{ variant: mug, quantity: 3 }], { email: `${randomUUID()}@example.com` }));
  const { data } = await olga.shop.GET("/v1/admin/sales/orders/{order}", { params: { path: { order } } });
  const sku = data?.lines[0]?.sku ?? "";
  const product = await productOf(olga, sku);
  await signIn(page, olga, `/catalog/products/${product}`);
  await expect(levels(page).getByRole("row", { name: `${sku}, Blue 100 3 97` })).toBeVisible();
  await isUsable(page);
  await levels(page).getByRole("link", { name: sku }).click();
  await expect(page.getByRole("heading", { name: `Stock of ${sku}` })).toBeVisible();
  await expect(page.getByText("Blue mug, Blue")).toBeVisible();
  await expect(atMain(page)).toContainText("Main100397");
  await isUsable(page);

  // Less on the shelf than orders hold: nothing is left, and not less than that.
  await add(olga, mug, -98);
  await page.reload();
  await expect(atMain(page)).toContainText("Main230");
  await page.getByRole("region", { name: "Held at Main" }).getByRole("link", { name: `Order with the ID ${order}` }).click();
  await expect(page.getByRole("heading", { name: /^Order / })).toBeVisible();
});

test("never counted is not zero", async ({ page }) => {
  const olga = await owner();
  const { product, sku, variants } = await uncounted(olga, ["Blue", "Red"]);
  await olga.shop.PUT("/v1/admin/inventory/locations/{id}/levels", { params: { path: { id: await mainPlace(olga) } }, body: { levels: [{ variant: variants[1] ?? "", quantity: 0 }] } });
  await signIn(page, olga, `/catalog/products/${product}`);
  await expect(levels(page).getByRole("row", { name: `${sku}-Blue, Blue Never counted – –` })).toBeVisible();
  await expect(levels(page).getByRole("row", { name: `${sku}-Red, Red 0 0 0` })).toBeVisible();
  await levels(page).getByRole("link", { name: `${sku}-Blue` }).click();
  await expect(atMain(page)).toContainText("Never counted");
  await expect(page.getByText("Nothing has happened yet.")).toBeVisible();
  await isUsable(page);
});

test("the stock is corrected, and never twice", async ({ page }) => {
  const olga = await owner();
  const { product, variants: [pot = ""] } = await uncounted(olga);
  await add(olga, pot, 3);
  await signIn(page, olga, `/inventory/products/${product}/variants/${pot}`);
  await page.getByRole("button", { name: "Correct the stock at Main" }).click();
  await isUsable(page);
  await page.getByLabel("What has happened?").selectOption("They are damaged");
  const pieces = page.getByLabel("How many pieces?");
  await pieces.fill("5");
  await page.getByLabel("Note").fill("Water");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(pieces).toHaveAccessibleDescription("There are only 3");
  await expect(pieces).toHaveValue("5");
  await isUsable(page);
  await pieces.fill("two");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(pieces).toHaveAccessibleDescription(/Enter a number up to/);
  expect(await historyOf(olga, pot)).toHaveLength(1);

  // The shop does it, and nobody hears of it.
  await page.route("**/changes", async (route) => {
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  await pieces.fill("2");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("dialog").getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(atMain(page)).toContainText("Main101");
  await expect(page.getByRole("region", { name: "What happened" }).getByRole("row", { name: /Main -2 1 Damaged Water/ })).toBeVisible();
  expect((await historyOf(olga, pot)).map((one) => one.change)).toEqual([-2, 3]);
});

test("a shelf is counted, and a change meanwhile stops the count", async ({ page }) => {
  const olga = await owner();
  const { product, sku, variants: [blue = "", red = "", sand = ""] } = await uncounted(olga);
  await add(olga, blue, 4);
  await signIn(page, olga, `/catalog/products/${product}`);
  await page.getByRole("link", { name: "Count" }).click();
  await expect(page.getByRole("heading", { name: "Count Tea pot" })).toBeVisible();
  const counted = (colour: string) => page.getByLabel(`Counted: ${sku}-${colour}, ${colour}`);
  await expect(counted("Blue")).toHaveValue("4");
  await expect(counted("Red")).toHaveValue("");
  await isUsable(page);

  // Blue is not in the request, so the problem is in its first line, and in the third one of the page.
  await counted("Sand").fill("many");
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(counted("Sand")).toHaveAccessibleDescription(/Enter 0 to/);
  await expect(counted("Blue")).toHaveAttribute("aria-invalid", "false");
  await isUsable(page);

  await counted("Sand").fill("0");
  await counted("Blue").fill("6");
  await add(olga, blue, 1);
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(page.getByText("The stock has changed since you opened this page")).toBeVisible();
  await isUsable(page);
  expect(await historyOf(olga, sand)).toEqual([]);
  await page.getByRole("button", { name: "Load the stock again" }).click();
  await expect(counted("Blue")).toHaveValue("5");
  await expect(counted("Sand")).toHaveValue("");

  await counted("Blue").fill("6");
  await counted("Sand").fill("0");
  await page.getByLabel("Note").fill("Inventory 2027");
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(page.getByText("2 levels are saved.")).toBeVisible();
  expect((await historyOf(olga, blue))[0]).toMatchObject({ change: 1, quantity: 6, reason: "counted", note: "Inventory 2027" });
  expect((await historyOf(olga, sand))[0]).toMatchObject({ quantity: 0, reason: "counted" });
  expect(await historyOf(olga, red)).toEqual([]);
  // The next count goes on with the new versions.
  await counted("Blue").fill("7");
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(page.getByText("One level is saved.")).toBeVisible();
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(page.getByText("Nothing was different")).toBeVisible();
});

test("each location has its own numbers", async ({ page }) => {
  const olga = await owner();
  const { product, sku, variants: [pot = ""] } = await uncounted(olga);
  const name = `Lyon ${sku}`;
  const { data: lyon } = await olga.shop.POST("/v1/admin/inventory/locations", { body: { code: `lyon_${sku}`, name } });
  await add(olga, pot, 8);
  await signIn(page, olga, `/inventory/products/${product}/count`);
  await page.getByLabel("Location").selectOption(name);
  await page.getByRole("button", { name: "Show" }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  const field = page.getByLabel(`Counted: ${sku}-Blue`);
  await expect(field).toHaveValue("");
  await field.fill("2");
  // Whoever goes to another shelf does not lose a count by accident.
  await page.getByLabel("Location").selectOption("Main");
  await page.getByRole("button", { name: "Show" }).click();
  await page.getByRole("dialog").getByRole("button").first().click();
  await expect(field).toHaveValue("2");
  await page.getByRole("button", { name: "Save the count" }).click();
  await expect(page.getByText("One level is saved.")).toBeVisible();
  await page.goto(`/inventory/stock?location=${lyon?.id}`);
  await expect(page.getByRole("region", { name }).getByRole("row")).toHaveCount(2);
  await isUsable(page);
  await page.getByRole("link", { name: `${sku}-Blue` }).click();
  await expect(atMain(page)).toContainText("Main808");
  await expect(levels(page).getByRole("row", { name: new RegExp(`^${name}`) })).toContainText("202");
});

test("the audit record says who it was, to those who may read it", async ({ page, browser }) => {
  const olga = await owner();
  const ben = await withPermissions("inventory.view", "inventory.edit");
  const { product, variants: [pot = ""] } = await uncounted(olga);
  await add(olga, pot, 3);
  await add(ben, pot, 1);
  const address = `/inventory/products/${product}/variants/${pot}`;
  await signIn(page, olga, address);
  const who = page.getByRole("region", { name: "Who has done it" });
  await expect(who.getByRole("row", { name: new RegExp(`${ben.name} Corrected`) })).toBeVisible();
  await expect(who.getByRole("row", { name: new RegExp(`${olga.name} Corrected`) })).toBeVisible();
  const other = await browser.newPage();
  await signIn(other, ben, address);
  await expect(other.getByRole("region", { name: "What happened" }).getByRole("row")).toHaveCount(3);
  await other.waitForLoadState("networkidle");
  await expect(other.getByRole("heading", { name: "Who has done it" })).toHaveCount(0);
  await expect(other.getByRole("link", { name: "To the product" })).toHaveCount(0);
  await other.close();
});

test("each page and button needs its permission", async ({ page, browser }) => {
  const olga = await owner();
  const { product, variants: [pot = ""] } = await uncounted(olga);
  await add(olga, pot, 3);
  await signIn(page, await withPermissions("inventory.view"), "/inventory/stock");
  await expect(page.getByRole("heading", { name: "Stock", exact: true })).toBeVisible();
  await page.goto(`/inventory/products/${product}/variants/${pot}`);
  await expect(atMain(page)).toContainText("Main303");
  await expect(page.getByRole("button", { name: /Correct/ })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Count" })).toHaveCount(0);
  await page.goto(`/inventory/products/${product}/count`);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  const other = await browser.newPage();
  await signIn(other, await withPermissions("catalog.view"), `/catalog/products/${product}`);
  await expect(other.getByRole("heading", { name: "Tea pot" })).toBeVisible();
  await other.waitForLoadState("networkidle");
  await expect(other.getByRole("heading", { name: "Stock", exact: true })).toHaveCount(0);
  await other.close();
});
