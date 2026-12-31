import { expect, isUsable, test } from "../../../tests/check.ts";
import { newMarket } from "../../../tests/market.ts";
import { owner, signIn, withPermissions } from "../../../tests/people.ts";

test("payment methods are chosen, moved and removed", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const saved = async () => (await olga.shop.GET("/v1/admin/payment/markets/{market}", { params: { path: { market: market.id } } })).data?.methods;
  const { data } = await olga.shop.GET("/v1/admin/payment/providers");
  const described = (code: string) => data?.providers.find((one) => one.provider === code)?.description ?? "";
  await signIn(page, olga, market.page);
  await expect(page.getByText("this market offers no payment method")).toBeVisible();
  await page.getByRole("link", { name: "Choose the payment methods" }).click();
  const line = (number: number) => page.getByRole("group", { name: `Method ${number}` });
  const add = async (number: number, provider: string, name: string) => {
    await page.getByRole("button", { name: "Add a method" }).click();
    await line(number).getByLabel("Provider").selectOption(described(provider));
    await line(number).getByLabel("Name").fill(name);
  };
  await add(1, "test", "Card");
  await expect(line(1).getByText("“Card” takes no real money")).toBeVisible();
  await add(2, "bank_transfer", "Transfer");
  await line(2).getByLabel("Days to pay").fill("ten");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(line(2).getByLabel("What the buyer reads")).toHaveAccessibleDescription(/Enter the bank account/);
  await expect(line(2).getByLabel("Days to pay")).toHaveAccessibleDescription(/Enter 1 to 90/);
  await isUsable(page);
  expect(await saved()).toBeUndefined();
  await line(2).getByLabel("What the buyer reads").fill("IBAN FR00 1234");
  await line(2).getByLabel("Days to pay").fill("10");
  await page.getByRole("button", { name: "Move up method 2" }).click();
  await expect(line(1).getByLabel("Name")).toHaveValue("Transfer");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: /^(Transfer|Card)$/ })).toHaveText(["Transfer", "Card"]);
  await expect(page.getByText("“Card” takes no real money")).toBeVisible();
  expect(await saved()).toEqual([
    { provider: "bank_transfer", name: "Transfer", instructions: "IBAN FR00 1234", days: 10 },
    { provider: "test", name: "Card", instructions: null, days: null },
  ]);
  await page.getByRole("link", { name: "Choose the payment methods" }).click();
  await page.getByRole("button", { name: "Remove method 2" }).click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("button", { name: "Open the market" })).toBeVisible();
  await expect(page.getByText("takes no real money")).toHaveCount(0);
  expect((await saved())?.map((one) => one.provider)).toEqual(["bank_transfer"]);
});

test("what somebody else has chosen meanwhile stays", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const params = { path: { market: market.id } };
  await signIn(page, olga, `/payment/markets/${market.id}`);
  await page.getByRole("button", { name: "Add a method" }).click();
  await page.getByLabel("Name").fill("Mine");
  await olga.shop.PUT("/v1/admin/payment/markets/{market}", { params, body: { methods: [{ provider: "cash_on_delivery", name: "Theirs" }] } });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Somebody has changed it")).toBeVisible();
  await page.getByRole("button", { name: "Load it again" }).click();
  await expect(page.getByLabel("Name")).toHaveValue("Theirs");
});

test("without the permission, payment methods are only shown", async ({ page }) => {
  const market = await newMarket(await owner());
  await signIn(page, await withPermissions("catalog.view", "payment.view"), market.page);
  await expect(page.getByText("this market offers no payment method")).toBeVisible();
  await expect(page.getByRole("link", { name: "Choose the payment methods" })).toHaveCount(0);
  await page.goto(`/payment/markets/${market.id}`);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
});
