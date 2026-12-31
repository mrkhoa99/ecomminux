import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, idOf, sell } from "../../../tests/selling.ts";

const own = () => `${randomUUID().slice(0, 8)}@example.com`;
const parcelsOf = async ({ shop }: Person, order: string) => (await shop.GET("/v1/admin/fulfilment/orders/{order}/parcels", { params: { path: { order } } })).data;
const fact = (page: Page, name: string) => page.locator(".facts > div").filter({ has: page.getByText(name, { exact: true }) });

async function ordered(olga: Person) {
  const mug = await sell(olga.shop, "Blue mug", "12.50", ["Blue"]);
  const plate = await sell(olga.shop, "Large plate", "20.00");
  const number = await buy([{ variant: mug, quantity: 3 }, { variant: plate, quantity: 1 }], { email: own() });
  return { number, id: await idOf(olga.shop, number), mug, plate };
}

test("an order leaves in two parcels", async ({ page }) => {
  const olga = await owner();
  const { number, id, mug, plate } = await ordered(olga);
  await signIn(page, olga, "/fulfilment/open-orders");
  await page.getByRole("link", { name: number }).click();
  await expect(page.getByRole("row", { name: /Blue mug Main 3/ })).toBeVisible();
  await page.getByRole("link", { name: "Send a parcel" }).click();
  const mugs = page.getByLabel("Blue mug, Blue");
  const plates = page.getByLabel("Large plate");
  await expect(mugs).toHaveValue("3");
  await isUsable(page);

  // The plate stays, so the shop knows the mug as another line than the page.
  await mugs.fill("0");
  await plates.fill("5");
  await page.getByLabel("Carrier").fill("DHL");
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(plates).toHaveAccessibleDescription(/The order has only 1 here/);
  await expect(mugs).toHaveAttribute("aria-invalid", "false");
  await expect(page.getByLabel("Carrier")).toHaveValue("DHL");
  await isUsable(page);
  expect((await parcelsOf(olga, id))?.parcels).toEqual([]);

  await plates.fill("0");
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(page.getByRole("alert")).toContainText("Send at least one variant");

  await plates.fill("1");
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(page.getByRole("heading", { name: `Order ${number}` })).toBeVisible();
  await expect(fact(page, "Inside")).toContainText("1 × Large plate");
  await expect(fact(page, "Carrier")).toContainText("DHL");
  await isUsable(page);
  expect((await parcelsOf(olga, id))?.to_send).toMatchObject([{ variant: mug, quantity: "3" }]);

  // The whole rest, without typing.
  await page.getByRole("link", { name: "Send a parcel" }).click();
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(page.getByText("There is nothing left to send.")).toBeVisible();
  const sent = await parcelsOf(olga, id);
  expect(sent?.parcels.map((one) => one.lines.map((line) => [line.variant, line.quantity]))).toEqual([[[plate, 1]], [[mug, 3]]]);
  await page.goto("/fulfilment/open-orders");
  await expect(page.getByRole("heading", { name: "To send" })).toBeVisible();
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.getByRole("link", { name: number })).toHaveCount(0);
});

test("a lost answer never sends two parcels", async ({ page }) => {
  const olga = await owner();
  const { id } = await ordered(olga);
  await signIn(page, olga, `/fulfilment/orders/${id}/send`);
  await page.getByLabel("Blue mug, Blue").fill("1");
  await page.route("**/parcels", async (route) => {
    // The shop does it, and nobody hears of it.
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(page.getByLabel("Blue mug, Blue")).toHaveValue("1");
  await page.getByRole("button", { name: "Send the parcel" }).click();
  await expect(page.getByRole("heading", { name: "Parcels" })).toBeVisible();
  expect((await parcelsOf(olga, id))?.parcels).toHaveLength(1);
});

test("a number is corrected, and a parcel comes back", async ({ page }) => {
  const olga = await owner();
  const { id, mug } = await ordered(olga);
  const [location = ""] = (await parcelsOf(olga, id))?.to_send.map((one) => one.location) ?? [];
  await olga.shop.POST("/v1/admin/fulfilment/orders/{order}/parcels", { params: { path: { order: id } }, body: { location, carrier: "DHL", tracking: "WRONG" } });
  const reasons = async () => (await olga.shop.GET("/v1/admin/inventory/variants/{variant}/changes", { params: { path: { variant: mug } } })).data?.items.map((one) => one.reason);
  expect(await reasons()).not.toContain("returned");
  await signIn(page, olga, `/sales/orders/${id}`);
  await page.getByRole("button", { name: "Correct the number" }).click();
  await isUsable(page);
  await page.getByLabel("Tracking number").fill("JD0147");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(fact(page, "Tracking number")).toContainText("JD0147");
  await expect(fact(page, "Carrier")).toContainText("DHL");
  await page.getByRole("button", { name: "It has come back" }).click();
  await expect(page.getByRole("dialog")).toContainText("You cannot undo this");
  await isUsable(page);
  await page.getByRole("button", { name: "Yes, all of them" }).click();
  await expect(fact(page, "State").first()).toContainText("Back");
  await expect(page.getByRole("button", { name: "It has come back" })).toHaveCount(0);
  expect((await parcelsOf(olga, id))?.parcels[0]?.state).toBe("returned");
  expect(await reasons()).toContain("returned");
});

test("each part needs its permission", async ({ page, browser }) => {
  const olga = await owner();
  const { id } = await ordered(olga);
  await signIn(page, await withPermissions("sales.view", "fulfilment.view"), `/sales/orders/${id}`);
  await expect(page.getByRole("heading", { name: "Still to send" })).toBeVisible();
  // Without the permission for locations, they have a number.
  await expect(page.getByRole("cell", { name: /^Location \d+$/ }).first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Send a parcel" })).toHaveCount(0);
  const other = await browser.newPage();
  await signIn(other, await withPermissions("sales.view"), `/sales/orders/${id}`);
  await expect(other.getByRole("heading", { name: "Goes to" })).toBeVisible();
  // Parts are loaded later, so one that is wrongly there may not be seen yet.
  await other.waitForLoadState("networkidle");
  await expect(other.getByRole("heading", { name: "Parcels" })).toHaveCount(0);
  await expect(other.getByRole("link", { name: "To send" })).toHaveCount(0);
  await other.close();
});
