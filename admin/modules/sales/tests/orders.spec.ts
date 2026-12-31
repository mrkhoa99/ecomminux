import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";
import { buy, sell } from "../../../tests/selling.ts";

const own = () => `${randomUUID().slice(0, 8)}@example.com`;

test("orders are found by email address, number and state, also after going back", async ({ page }) => {
  const olga = await owner();
  const variant = await sell(olga.shop, "Blue mug", "12.50");
  const [email, other] = [own(), own()];
  const first = await buy([{ variant, quantity: 1 }], { email });
  const second = await buy([{ variant, quantity: 2 }], { email });
  const declined = await buy([{ variant, quantity: 1 }], { email: other, token: "decline" });
  await signIn(page, olga, "/sales/orders");
  const lines = page.getByRole("table").getByRole("link");
  const find = page.getByLabel("Number or email address");
  await find.fill(email.toUpperCase());
  await page.keyboard.press("Enter");
  await expect(lines).toHaveText([second, first]);
  // 25.00, 5.00 for shipping and 10 % tax on both.
  await expect(page.getByRole("row", { name: second })).toContainText("33.00");
  await isUsable(page);
  await lines.first().click();
  await expect(page.getByRole("heading", { name: `Order ${second}` })).toBeVisible();
  await page.goBack();
  await expect(lines).toHaveCount(2);
  await expect(find).toHaveValue(email.toUpperCase());

  await find.fill(declined.replaceAll("-", "").toLowerCase());
  await page.getByRole("button", { name: "Search" }).click();
  await expect(lines).toHaveText([declined]);
  await page.getByLabel("State").selectOption("Confirmed");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page.getByText("No order fits.")).toBeVisible();
});

test("the sum of the chosen days is the one of the shop", async ({ page }) => {
  const olga = await owner();
  const variant = await sell(olga.shop, "Blue mug", "12.50");
  await buy([{ variant, quantity: 1 }], { email: own() });
  await signIn(page, olga, "/sales/orders");
  await expect(page.getByText("Choose the first and the last day")).toBeVisible();
  const answer = page.waitForResponse((one) => one.url().includes("/v1/admin/sales/sums"));
  await page.getByRole("button", { name: "This month" }).click();
  const { lines } = (await (await answer).json()) as { lines: { orders: number; total: { amount: string } }[] };
  expect(lines).toHaveLength(1);
  const amount = Number(lines[0]?.total.amount).toLocaleString("en-GB", { minimumFractionDigits: 2 });
  await expect(page.getByText(/confirmed orders? for/)).toContainText(amount);
  await expect(page.getByText(/confirmed orders? for/)).toContainText(`${lines[0]?.orders} confirmed`);
  await expect(page.getByRole("button", { name: "This month" })).toHaveAttribute("aria-pressed", "true");
  await expect(page).toHaveURL(/from=\d{4}-\d\d-01&until=/);
  await page.goto("/sales/orders?from=2020-01-01&until=2020-01-02");
  await expect(page.getByText("There are no confirmed orders on these days.")).toBeVisible();
  await page.goto("/sales/orders?from=2020-01-02&until=2020-01-01");
  await expect(page.getByText("It must not be before the first day").first()).toBeVisible();
});

test("one order with everything that was bought", async ({ page }) => {
  const olga = await owner();
  const mug = await sell(olga.shop, "Blue mug", "12.50");
  const plate = await sell(olga.shop, "Large plate", "20.00");
  const email = own();
  const number = await buy([{ variant: mug, quantity: 2 }, { variant: plate, quantity: 1 }], { email, name: "Grace Example" });
  const declined = await buy([{ variant: mug, quantity: 1 }], { email, token: "decline" });
  await signIn(page, olga, `/sales/orders?find=${number}`);
  await page.getByRole("link", { name: number }).click();
  for (const text of ["Confirmed", "Blue mug", "Large plate", "Grace Example", "1 Long Road", "New York", email]) {
    await expect(page.getByText(text).first()).toBeVisible();
  }
  const fact = (name: string) => page.locator(".facts > div").filter({ has: page.getByText(name, { exact: true }) });
  await expect(fact("Products")).toContainText("45.00");
  await expect(fact("Shipping")).toContainText("5.00");
  await expect(fact("Tax")).toContainText("5.00");
  await expect(fact("Total")).toContainText("55.00");
  await expect(page.getByRole("heading", { name: "Payment" })).toBeVisible();
  await expect(fact("Amount")).toContainText("55.00");
  await expect(page.getByText("This was a test, without real money.")).toBeVisible();
  await isUsable(page);

  await page.goto(`/sales/orders?find=${declined}`);
  await page.getByRole("link", { name: declined }).click();
  await expect(page.getByText("The payment was declined")).toBeVisible();
  await page.goto("/sales/orders/999999999");
  await expect(page.getByRole("link", { name: "All orders" })).toBeVisible();
  await expect(page.getByRole("alert")).toBeVisible();
});

test("without the permissions, there is no payment and no page", async ({ page, browser }) => {
  const olga = await owner();
  const number = await buy([{ variant: await sell(olga.shop, "Blue mug", "12.50"), quantity: 1 }], { email: own() });
  const ben = await withPermissions("sales.view");
  await signIn(page, ben, `/sales/orders?find=${number}`);
  await page.getByRole("link", { name: number }).click();
  await expect(page.getByRole("heading", { name: "Goes to" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Payment" })).toHaveCount(0);
  const other = await browser.newPage();
  await signIn(other, await withPermissions("catalog.view"), "/sales/orders");
  await expect(other.getByRole("link", { name: "Orders", exact: true })).toHaveCount(0);
  await expect(other.getByRole("table")).toHaveCount(0);
  await other.close();
});
