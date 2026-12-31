import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, idOf, sell } from "../../../tests/selling.ts";

const own = () => `${randomUUID().slice(0, 8)}@example.com`;

test("an order is cancelled with a reason, and its documents follow", async ({ page }) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 2 }], { email: own() });
  const id = await idOf(olga.shop, number);
  const order = async () => (await olga.shop.GET("/v1/admin/sales/orders/{order}", { params: { path: { order: id } } })).data;
  await signIn(page, olga, `/sales/orders/${id}`);
  const documents = page.getByRole("region", { name: "Invoices and credit notes" });
  // It comes a moment after the order.
  await expect(documents.getByRole("link", { name: /^INV-/ })).toBeVisible({ timeout: 15_000 });
  const cancel = page.getByRole("button", { name: "Cancel the order" });
  await cancel.click();
  await isUsable(page);
  await page.getByRole("button", { name: "Keep the order" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect((await order())?.state).toBe("confirmed");

  await cancel.click();
  await page.getByLabel("Reason").selectOption("Something was not available");
  await page.getByRole("dialog").getByRole("button", { name: "Cancel the order" }).click();
  await expect(page.getByRole("dialog")).toContainText(`Order ${number} is cancelled`);
  await expect(page.getByRole("dialog")).toContainText("The shop gives the money back by itself.");
  await isUsable(page);
  await page.getByRole("button", { name: "Close" }).click();
  await expect(cancel).toHaveCount(0);
  await expect(page.locator(".state")).toHaveText("Cancelled");
  await expect(page.getByText("Something was not available")).toBeVisible();
  expect(await order()).toMatchObject({ state: "cancelled", cancel_reason: "not_available" });

  const credit = documents.getByRole("link", { name: /^CN-/ });
  await expect(credit).toBeVisible({ timeout: 15_000 });
  await credit.click();
  await expect(page.getByText(/^Takes back invoice INV-\d+$/)).toBeVisible();
  await isUsable(page);
});

test("a parcel on its way keeps the order", async ({ page }) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email: own() });
  const id = await idOf(olga.shop, number);
  const params = { path: { order: id } };
  const { data } = await olga.shop.GET("/v1/admin/fulfilment/orders/{order}/parcels", { params });
  await olga.shop.POST("/v1/admin/fulfilment/orders/{order}/parcels", { params, body: { location: data?.to_send[0]?.location ?? "" } });
  await signIn(page, olga, `/sales/orders/${id}`);
  await page.getByRole("button", { name: "Cancel the order" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel the order" }).click();
  await expect(page.getByRole("dialog").getByRole("alert")).toContainText("A parcel of this order has left. Mark it as back first");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator(".state")).toHaveText("Confirmed");
});

test("without the permission, nobody cancels", async ({ page }) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email: own() });
  await signIn(page, await withPermissions("sales.view"), `/sales/orders/${await idOf(olga.shop, number)}`);
  await expect(page.getByRole("heading", { name: "Goes to" })).toBeVisible();
  // Parts are loaded later, so one that is wrongly there may not be seen yet.
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Cancel the order" })).toHaveCount(0);
});
