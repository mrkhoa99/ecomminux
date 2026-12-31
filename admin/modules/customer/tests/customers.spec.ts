import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, idOf, register, sell } from "../../../tests/selling.ts";

const own = (name = "ada") => `${name}-${randomUUID().slice(0, 8)}@example.com`;
const home = { name: "Ada Example", street: "1 Long Road", city: "New York", postcode: "10001", country: "US", phone: "555 0100" };
const fact = (page: Page, name: string) => page.locator(".facts > div").filter({ has: page.getByText(name, { exact: true }) });

async function ada() {
  const email = own();
  const customer = await register("Ada Example", email);
  const { error } = await customer.shop.POST("/v1/customer/addresses", { body: { address: home } });
  expect(error).toBeUndefined();
  return { ...customer, email };
}

test("staff find a customer by the email address, and see only the orders of the account", async ({ page }) => {
  const olga = await owner();
  const { email, session } = await ada();
  const mug = await sell(olga.shop, "Blue mug", "12.50");
  const lines = [{ variant: mug, quantity: 1 }];
  const first = await buy(lines, { email, session });
  // The same customer with another address in the order, and a stranger with this one.
  const second = await buy(lines, { email: own("work"), session });
  const strange = await buy(lines, { email });
  await signIn(page, olga);
  await page.getByRole("link", { name: "Customers" }).click();
  await page.getByLabel("Email address").fill(email.toUpperCase());
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page.getByRole("region", { name: "Customers" }).getByRole("row")).toHaveCount(2);
  await isUsable(page);
  await page.getByRole("link", { name: "Ada Example" }).click();
  await expect(page.getByRole("heading", { name: "Ada Example" })).toBeVisible();
  await expect(fact(page, "Email address")).toContainText(email);
  await expect(fact(page, "Group")).toContainText("General");
  await expect(page.getByText("Usual address")).toBeVisible();
  await expect(page.locator("address")).toContainText("1 Long Road");
  const orders = page.getByRole("region", { name: "Orders" });
  await expect(orders.getByRole("link", { name: first })).toBeVisible();
  await expect(orders.getByRole("link", { name: second })).toBeVisible();
  await expect(orders.getByRole("link", { name: strange })).toHaveCount(0);
  await isUsable(page);
  await orders.getByRole("link", { name: first }).click();
  await page.getByRole("link", { name: "Customer with an account" }).click();
  await expect(page.getByRole("heading", { name: "Ada Example" })).toBeVisible();
  await page.goto(`/customer/accounts?email=${own("nobody")}`);
  await expect(page.getByText("No customer fits.")).toBeVisible();
});

test("a customer moves to another group", async ({ page }) => {
  const olga = await owner();
  const { id, email } = await ada();
  const name = `Resellers ${id}`;
  const { data: group } = await olga.shop.POST("/v1/admin/customer/groups", { body: { code: `resellers_${id}`, name } });
  await signIn(page, olga, `/customer/accounts/${id}`);
  await page.getByRole("button", { name: "Change the group" }).click();
  await isUsable(page);
  await page.getByRole("dialog").getByLabel("Group").selectOption(name);
  await page.getByRole("button", { name: "Save" }).click();
  await expect(fact(page, "Group")).toContainText(name);
  expect((await olga.shop.GET("/v1/admin/customer/accounts/{id}", { params: { path: { id } } })).data?.group).toBe(group?.id);
  await page.getByRole("link", { name: "All customers" }).click();
  await page.getByLabel("Group").selectOption(name);
  await page.getByRole("button", { name: "Search" }).click();
  const rows = page.getByRole("region", { name: "Customers" }).getByRole("row");
  await expect(rows).toHaveCount(2);
  await expect(rows.last()).toContainText(email);
});

test("the export is a file, and a refusal is explained", async ({ page }) => {
  const olga = await owner();
  const { id, email, session } = await ada();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email, session });
  await signIn(page, olga, `/customer/accounts/${id}`);
  await page.getByRole("button", { name: "Export the data" }).click();
  await isUsable(page);
  await page.route("**/data", (route) => route.abort());
  await page.getByRole("button", { name: "Save the file" }).click();
  await expect(page.getByRole("dialog").getByRole("alert")).toBeVisible();
  await page.unroute("**/data");
  const saving = page.waitForEvent("download");
  await page.getByRole("button", { name: "Save the file" }).click();
  const file = await saving;
  expect(file.suggestedFilename()).toBe(`customer-${id}.json`);
  const text = readFileSync(await file.path(), "utf8");
  expect(JSON.parse(text)).toMatchObject({ account: { email } });
  for (const part of ["1 Long Road", number]) expect(text).toContain(part);
  await expect(page.getByText("The file is saved.")).toBeVisible();
  await isUsable(page);
});

test("a customer is deleted once, and the orders stay", async ({ page }) => {
  const olga = await owner();
  const { id, email, session } = await ada();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email, session });
  const order = await idOf(olga.shop, number);
  const account = async () => (await olga.shop.GET("/v1/admin/customer/accounts/{id}", { params: { path: { id } } })).response.status;
  await signIn(page, olga, `/customer/accounts/${id}`);
  await page.getByRole("button", { name: "Delete the customer" }).click();
  await expect(page.getByRole("dialog")).toContainText("Orders, invoices, payments and parcels stay");
  await isUsable(page);
  await page.getByRole("button", { name: "Keep the customer" }).click();
  expect(await account()).toBe(200);
  await page.getByRole("button", { name: "Delete the customer" }).click();
  // The shop does it, and nobody hears of it.
  await page.route(`**/accounts/${id}`, async (route) => {
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  const sure = page.getByRole("dialog").getByRole("button", { name: "Delete the customer" });
  await sure.click();
  await expect(page.getByRole("dialog").getByRole("alert")).toBeVisible();
  await sure.click();
  await expect(page.getByRole("heading", { name: "The customer is deleted" })).toBeVisible();
  expect(await account()).toBe(404);
  await page.getByRole("button", { name: "To all customers" }).click();
  await expect(page.getByRole("heading", { name: "Customers" })).toBeVisible();
  await expect(page.getByText(email)).toHaveCount(0);
  await page.goto(`/sales/orders/${order}`);
  await expect(fact(page, "Email address")).toContainText(email);
  await page.getByRole("link", { name: "Customer with an account" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(page.getByRole("link", { name: "All customers" })).toBeVisible();
});

test("each part and button needs its permission", async ({ page, browser }) => {
  const olga = await owner();
  const { id, email, session } = await ada();
  const order = await idOf(olga.shop, await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email, session }));
  await signIn(page, await withPermissions("customer.view"), `/customer/accounts/${id}`);
  await expect(page.locator("address")).toBeVisible();
  // Parts are loaded later, so one that is wrongly there may not be seen yet.
  await page.waitForLoadState("networkidle");
  for (const name of ["Change the group", "Export the data", "Delete the customer"]) await expect(page.getByRole("button", { name })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Orders" })).toHaveCount(0);
  const other = await browser.newPage();
  await signIn(other, await withPermissions("sales.view"), `/sales/orders/${order}`);
  await expect(other.getByText("Customer with an account")).toBeVisible();
  await expect(other.getByRole("link", { name: "Customer with an account" })).toHaveCount(0);
  await other.goto(`/customer/accounts/${id}`);
  await expect(other.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  await other.close();
});
