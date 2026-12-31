import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, idOf, sell } from "../../../tests/selling.ts";

test("an invoice has the amounts of the shop, and is printed without the menu", async ({ page }) => {
  const olga = await owner();
  const email = `${randomUUID()}@example.com`;
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 2 }], { email, name: "Grace Example" });
  const id = await idOf(olga.shop, number);
  await signIn(page, olga, `/sales/orders/${id}`);
  await page.getByRole("link", { name: /^INV-/ }).click({ timeout: 15_000 });
  await expect(page.getByRole("heading", { name: /^Invoice INV-\d+$/ })).toBeVisible();
  for (const text of ["Mugs Ltd", "Tax number US123456", "Grace Example", number]) await expect(page.getByText(text)).toBeVisible();
  const fact = (name: string) => page.locator(".facts > div").filter({ has: page.getByText(name, { exact: true }) });
  await expect(fact("Without tax")).toContainText("30.00");
  await expect(fact("Tax")).toContainText("3.00");
  await expect(fact("Total")).toContainText("33.00");
  await expect(page.getByRole("region", { name: "Products" })).toContainText("10 %");
  await isUsable(page);
  await page.emulateMedia({ media: "print", colorScheme: "dark" });
  // Light letters cannot be read on paper.
  await expect(page.locator("body")).toHaveCSS("color", "rgb(28, 31, 36)");
  await expect(page.getByRole("navigation")).toBeHidden();
  await expect(page.getByRole("button", { name: "Print" })).toBeHidden();
  await expect(page.getByText("Mugs Ltd")).toBeVisible();
  await page.emulateMedia({ media: "screen", colorScheme: "light" });
  await page.goto(`/invoicing/orders/${id}/documents/999999999`);
  await expect(page.getByText("This order has no such document.")).toBeVisible();
});

test("without the permission, there are no invoices", async ({ page }) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email: `${randomUUID()}@example.com` });
  await signIn(page, await withPermissions("sales.view"), `/sales/orders/${await idOf(olga.shop, number)}`);
  await expect(page.getByRole("heading", { name: "Goes to" })).toBeVisible();
  // Parts are loaded later, so one that is wrongly there may not be seen yet.
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("heading", { name: "Invoices and credit notes" })).toHaveCount(0);
});
