/** The admin with the example module, and with one that has mistakes. */
import { expect, isUsable, test } from "./check.ts";
import { owner, signIn, withPermissions } from "./people.ts";

test.use({ baseURL: "http://127.0.0.1:4101", expected: "a mistake on purpose" });

test("a module has its own page, for people with its permission", async ({ page, browser }) => {
  await signIn(page, await owner());
  const menu = page.getByRole("navigation").getByRole("link");
  await expect(menu).toHaveText(["Start", "Orders", "To send", "Customers", "Products", "Missing prices", "Stock", "Gift cards", "Markets", "Locations", "Tax", "Staff"]);
  await page.getByRole("link", { name: "Gift cards" }).click();
  await expect(page.getByRole("cell", { name: "MUG-1234" })).toBeVisible();
  await isUsable(page);

  const other = await browser.newPage({ baseURL: "http://127.0.0.1:4101" });
  await signIn(other, await withPermissions("sales.view"), "/gift_cards");
  await expect(other.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  await expect(other.getByRole("link", { name: "Gift cards" })).toBeHidden();
  await other.close();
});

test("without the module, nothing of it is there", async ({ page }) => {
  await signIn(page, await owner(), "http://127.0.0.1:4100/");
  await page.goto("http://127.0.0.1:4100/gift_cards");
  await expect(page.getByRole("heading", { name: "There is no such page" })).toBeVisible();
  await page.goto("http://127.0.0.1:4100/");
  await expect(page.getByRole("navigation").getByRole("link")).toHaveText(["Start", "Orders", "To send", "Customers", "Products", "Missing prices", "Stock", "Markets", "Locations", "Tax", "Staff"]);
});

test("panels get the record, are in order, and a broken one breaks nothing", async ({ page }) => {
  await signIn(page, await owner(), "/components");
  const panels = page.locator(".place.panels");
  await expect(panels.getByRole("heading", { level: 2 })).toHaveText(["Gift card", "Board", "The last panel"]);
  await expect(panels.getByText("A card for “Mug” costs €9.90.")).toBeVisible();
  await expect(panels.getByRole("alert").first()).toContainText("Something from “broken_parts” has a mistake");
  await expect(panels.locator("> *").first()).toHaveRole("alert");
  await isUsable(page);
});

test("a column, a filter and a button of a module", async ({ page }) => {
  await signIn(page, await owner(), "/components");
  const table = page.getByRole("region", { name: "With lines" });
  await expect(table.getByRole("columnheader")).toHaveText(["Product", "Price", "Changed", "As a gift card"]);
  await expect(table.getByRole("row", { name: "Mug" }).getByRole("cell").last()).toHaveText("Yes");
  await expect(table.getByRole("row", { name: "Sofa" }).getByRole("cell").last()).toHaveText("No");
  const filter = page.getByRole("button", { name: "Only mugs" });
  await filter.click();
  await expect(table.getByRole("row", { name: "Sofa" })).toBeHidden();
  await filter.click();
  await expect(table.getByRole("row", { name: "Sofa" })).toBeVisible();
  await page.getByRole("button", { name: "Make a gift card" }).click();
  await expect(page.getByRole("dialog", { name: "A gift card for Mug?" })).toBeVisible();
});

test("a broken column breaks only its cells", async ({ page }) => {
  const olga = await owner();
  await signIn(page, olga, "/access/staff");
  const line = page.getByRole("row", { name: olga.name });
  await expect(line.getByRole("cell").nth(4)).toHaveText("Error");
  await expect(line.getByRole("cell").nth(5)).toHaveText(`None by ${olga.name}`);
});

test("fields of a module are saved with the form", async ({ page }) => {
  await signIn(page, await owner(), "/components");
  const own = page.getByRole("textbox", { name: "Text on the gift card" });
  await expect(own).toHaveValue("Enjoy your Mug");
  await own.fill("Hi");
  const save = page.getByRole("button", { name: "Save" });
  await save.click();
  // The page comes first, and nothing of the module is sent if that is refused.
  await expect(page.getByText("Enter a name")).toBeVisible();
  await expect(page.getByText("Enter at least 5 letters")).toBeHidden();
  await page.getByRole("textbox", { name: "Text", exact: true }).fill("Mug");
  await save.click();
  await expect(page.getByText("The page is saved, but a part of it is not")).toBeVisible();
  await expect(page.getByText("Enter at least 5 letters")).toBeVisible();
  await expect(own).toBeFocused();
  await expect(page.getByText("Saved", { exact: true })).toBeHidden();
  await isUsable(page);
  await own.fill("Have fun");
  await save.click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  await expect(page.getByText("The page is saved, but")).toBeHidden();
});

test("a part without its permission is not loaded", async ({ page }) => {
  const loaded: string[] = [];
  page.on("request", (request) => loaded.push(request.url()));
  await signIn(page, await withPermissions("sales.view"), "/components");
  await expect(page.getByRole("heading", { name: "Gift card" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Make a gift card" })).toBeHidden();
  const has = (name: string) => loaded.some((url) => url.includes(`/assets/${name}-`));
  expect(has("panel")).toBe(true);
  expect(has("action")).toBe(false);
  expect(has("list")).toBe(false);
});

test("a component of a module works with the keyboard, and in each state", async ({ page }) => {
  await signIn(page, await owner(), "/components");
  const printed = page.getByRole("region", { name: "Printed" }).first();
  await expect(printed.getByText("Nothing here.")).toBeVisible();
  const move = page.getByRole("button", { name: "Move “Card for Olga” to “Printed”" });
  await move.first().press("Enter");
  await expect(page.getByRole("status").getByText("“Card for Olga” is now in “Printed”.")).toBeVisible();
  await expect(printed.getByRole("listitem")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Move “Card for Olga” to “Sent”" })).toBeFocused();
  // The second board refuses each move, and the third has no buttons.
  await expect(move).toHaveCount(1);
  await move.click();
  // Two others are always there, as examples of an error.
  await expect(page.getByRole("alert").getByText("The shop does not answer")).toHaveCount(3);
  await isUsable(page);
  await page.setViewportSize({ width: 360, height: 640 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
});
