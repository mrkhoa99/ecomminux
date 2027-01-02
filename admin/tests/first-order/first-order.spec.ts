/**
 * The owner of a new shop sets up everything with the admin, and a guest buys. The owner never uses the API or an address of a page,
 * only what can be seen. If a step is missing in the admin, this test cannot go on.
 */
import type { Page } from "@playwright/test";
import { connect } from "@ecomminux/client";
import { expect, test } from "../check.ts";
import { newOwner, password } from "../people.ts";
import { buy } from "../selling.ts";

const guest = () => connect({ address: process.env["SHOP_ADDRESS"] ?? "" });
const isOpen = async () => (await guest().GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel: "default" } } })).response.ok;

const click = (page: Page, name: string, role: "button" | "link" = "button") => page.getByRole(role, { name, exact: true }).click();
const fromMenu = (page: Page, name: string) => page.getByRole("navigation", { name: "Menu" }).getByRole("link", { name, exact: true }).click();
async function toMarket(page: Page) {
  await fromMenu(page, "Markets");
  await click(page, "Default", "link");
  await expect(page.getByRole("heading", { name: "Default", level: 1 })).toBeVisible();
}
const toProduct = async (page: Page) => {
  await fromMenu(page, "Products");
  await click(page, "Cook book", "link");
  await expect(page.getByRole("heading", { name: "Cook book", level: 1 })).toBeVisible();
};

test("from an empty shop to the first order", async ({ page }) => {
  const dialog = page.getByRole("dialog");

  await test.step("the owner signs in", async () => {
    await page.goto(`/password#${newOwner().code}`);
    await page.getByLabel("New password").fill(password);
    await click(page, "Save and sign in");
    await expect(page.getByText(/^Hello Olga/)).toBeVisible();
  });

  await test.step("tax rates, with a lower one for books", async () => {
    await fromMenu(page, "Tax");
    await page.getByLabel("Country").fill("US");
    await click(page, "Set the rates");
    await page.getByRole("group", { name: "Rate 1" }).getByLabel("Percent").fill("10");
    await click(page, "Add a rate");
    await page.getByRole("group", { name: "Rate 2" }).getByLabel("Class").fill("books");
    await page.getByRole("group", { name: "Rate 2" }).getByLabel("Percent").fill("4");
    await click(page, "Save");
    await expect(page.getByRole("row", { name: /^United States / })).toContainText("books 4%");
  });

  await test.step("a location", async () => {
    await fromMenu(page, "Locations");
    await click(page, "Add a location");
    await dialog.getByLabel("Name").fill("Main");
    await dialog.getByLabel("Code").fill("main");
    await dialog.getByRole("button", { name: "Add a location" }).click();
    await expect(page.getByRole("row", { name: /^Main main/ })).toBeVisible();
  });

  await test.step("the market: location, tax, shipping by weight, payment and seller", async () => {
    await toMarket(page);
    await click(page, "Choose the locations");
    await dialog.getByLabel("Choice 1").selectOption("Main");
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("listitem").getByText("Main", { exact: true })).toBeVisible();

    await click(page, "Change the tax settings");
    await dialog.getByLabel("Prices").selectOption("no");
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("definition").getByText("They are without tax")).toBeVisible();

    await click(page, "Add a shipping method", "link");
    await page.getByLabel("Name").fill("Standard");
    await page.getByLabel("Code", { exact: true }).fill("standard");
    const price = (number: number) => page.getByRole("group", { name: `Price ${number}` });
    await price(1).getByLabel("Up to, in grams").fill("1000");
    await price(1).getByLabel("Price in USD").fill("5");
    await click(page, "Add a price");
    await price(2).getByLabel("Up to, in grams").fill("5000");
    await price(2).getByLabel("Price in USD").fill("9");
    await click(page, "Add a shipping method");
    await expect(page.getByRole("row", { name: /^Standard / })).toContainText("Offered");

    await click(page, "Choose the payment methods", "link");
    await click(page, "Add a method");
    await page.getByLabel("Provider").selectOption("cash_on_delivery");
    await page.getByLabel("Name").fill("Pay at the door");
    await click(page, "Save");
    await expect(page.getByRole("listitem").getByText("Pay at the door")).toBeVisible();

    await click(page, "Enter the seller");
    const seller = { Company: "Books Ltd", "Street and number": "2 Port Street", Postcode: "10002", City: "New York", Country: "US", "Tax number": "US123456", "Numbers of invoices begin with": "INV-", "Numbers of credit notes begin with": "CN-" };
    for (const [label, value] of Object.entries(seller)) await dialog.getByLabel(label).fill(value);
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Books Ltd")).toBeVisible();
  });

  await test.step("a product with its price, stock, weight and tax class", async () => {
    await fromMenu(page, "Products");
    await click(page, "Add a product", "link");
    await page.getByLabel("Name", { exact: true }).fill("Cook book");
    await page.getByLabel("SKU, line 1").fill("COOK");
    await click(page, "Save as a draft");
    await expect(page.getByText("State: Draft")).toBeVisible();
    await click(page, "Put on sale");
    await expect(page.getByText("State: Active")).toBeVisible();

    await click(page, "Set prices", "link");
    await page.getByLabel("Price: COOK").fill("12.50");
    await click(page, "Save the prices");
    await expect(page.getByText("One price is saved.")).toBeVisible();
    await click(page, "To the product", "link");

    await click(page, "Count", "link");
    await page.getByLabel("Counted: COOK").fill("20");
    await click(page, "Save the count");
    await expect(page.getByText("One level is saved.")).toBeVisible();
    await click(page, "To the product", "link");

    await click(page, "Set the weight", "link");
    await page.getByLabel("Weight: COOK").fill("600");
    await click(page, "Save the weights");
    await expect(page.getByText("One weight is saved.")).toBeVisible();
    await click(page, "To the product", "link");

    await click(page, "Change the tax class");
    await dialog.getByLabel("Tax class").selectOption("books");
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("definition").getByText("books", { exact: true })).toBeVisible();
  });

  await test.step("the shop opens", async () => {
    expect(await isOpen()).toBe(false);
    await toMarket(page);
    await click(page, "Change Default");
    await dialog.getByLabel("Open").check();
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(dialog).toHaveCount(0);
    await click(page, "Open the market");
    await dialog.getByRole("button", { name: "Open the market" }).click();
    await expect(page.getByRole("button", { name: "Close the market" })).toBeVisible();
    expect(await isOpen()).toBe(true);
  });

  const number = await test.step("a guest finds the product and buys two", async () => {
    const find = async () => (await guest().GET("/v1/search/products", { params: { query: { channel: "default" } } })).data?.items ?? [];
    // The shop writes the index for shoppers a moment later.
    await expect.poll(async () => (await find()).map((one) => [one.name, one.price?.amount]), { timeout: 30_000 }).toEqual([["Cook book", "12.50"]]);
    const id = (await find())[0]?.id ?? "";
    const { data } = await guest().GET("/v1/search/products/{id}", { params: { path: { id }, query: { channel: "default" } } });
    return buy([{ variant: data?.variants[0]?.id ?? "", quantity: 2 }], { email: "ada@example.com", provider: "cash_on_delivery" });
  });

  await test.step("the owner sees the order with the right amounts, and its invoice", async () => {
    await fromMenu(page, "Orders");
    const order = page.getByRole("row", { name: number });
    await expect(order).toContainText("Confirmed");
    // Two books are 25.00. They weigh 1,200 g, so shipping is 9.00 and not 5.00. Books have 4 % tax and not 10 %, also on their shipping: 1.36.
    await expect(order).toContainText("35.36");
    await click(page, number, "link");
    const fact = (name: string) => page.locator(".facts > div").filter({ has: page.getByText(name, { exact: true }) });
    await expect(fact("Shipping")).toContainText("9.00");
    await expect(fact("Tax")).toContainText("1.36");
    await page.getByRole("link", { name: /^INV-/ }).click({ timeout: 30_000 });
    await expect(page.getByText("Books Ltd")).toBeVisible();
    await expect(page.getByRole("region", { name: "Products" })).toContainText("4 %");
    await toProduct(page);
    await expect(page.getByRole("region", { name: "Stock", exact: true }).getByRole("row", { name: /^COOK/ })).toContainText("20218");
  });
});
