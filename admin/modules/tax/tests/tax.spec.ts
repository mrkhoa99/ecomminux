import { expect, isUsable, test } from "../../../tests/check.ts";
import { newMarket } from "../../../tests/market.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

const ratesOf = async ({ shop }: Person, country: string) => (await shop.GET("/v1/admin/tax/countries/{country}", { params: { path: { country } } })).data;

test("a country gets its rates, and a new one for later", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga, ["IS", "MT"]);
  await signIn(page, olga, market.page);
  await expect(page.getByText("because they have no tax rates: Iceland, Malta")).toBeVisible();
  await page.goto("/tax/countries");
  await isUsable(page);
  await page.getByLabel("Country").fill("is");
  await page.getByRole("button", { name: "Set the rates" }).click();
  await expect(page.getByRole("heading", { name: "Tax rates of Iceland" })).toBeVisible();
  const line = (number: number) => page.getByRole("group", { name: `Rate ${number}` });
  await expect(line(1).getByLabel("Class")).toHaveValue("standard");
  await line(1).getByLabel("Percent").fill("24,5");
  await page.getByRole("button", { name: "Add a rate" }).click();
  await line(2).getByLabel("Class").fill("books");
  await line(2).getByLabel("Percent").fill("11");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(line(1).getByLabel("Percent")).toHaveAccessibleDescription(/Enter 0 to 100 with up to 4 decimals/);
  await isUsable(page);
  expect(await ratesOf(olga, "IS")).toBeUndefined();
  await line(1).getByLabel("Percent").fill("24");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("row", { name: /^Iceland .*standard 24%/ })).toBeVisible();

  await page.getByRole("link", { name: "Iceland" }).click();
  await page.getByRole("button", { name: "Add a rate" }).click();
  await line(3).getByLabel("Class").fill("standard");
  await line(3).getByLabel("Percent").fill("22");
  await line(3).getByLabel("Counts from").fill("2090-07-01T00:00");
  // The shop sorts them, so books are first.
  await page.getByRole("button", { name: "Remove rate 1" }).click();
  await expect(line(1).getByLabel("Percent")).toHaveValue("24");
  await expect(line(2).getByLabel("Percent")).toHaveValue("22");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("row", { name: /^Iceland standard 24% standard 22% from .*2090/ })).toBeVisible();
  const saved = await ratesOf(olga, "IS");
  expect(saved?.rates.map((one) => [one.class, one.percent])).toEqual([["standard", "24"], ["standard", "22"]]);
  // As on this computer, and not in UTC.
  expect(Date.parse(saved?.rates[1]?.starts_at ?? "")).toBe(new Date(2090, 6, 1).getTime());
  await page.goto(market.page);
  await expect(page.getByText("because they have no tax rates: Malta")).toBeVisible();
});

test("a country keeps what somebody else has saved, and needs a standard rate", async ({ page }) => {
  const olga = await owner();
  const put = (percent: string, version?: string) =>
    olga.shop.PUT("/v1/admin/tax/countries/{country}", { params: { path: { country: "LU" } }, body: { rates: [{ class: "standard", percent }], ...(version ? { version } : {}) } });
  const { data } = await put("17");
  await signIn(page, olga, "/tax/countries/LU");
  await page.getByLabel("Class").fill("books");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("alert")).toContainText("Send a rate for standard without a start");
  await put("16", data?.version);
  await page.getByLabel("Class").fill("standard");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Somebody has changed it")).toBeVisible();
  await page.getByRole("button", { name: "Load it again" }).click();
  await expect(page.getByLabel("Percent")).toHaveValue("16");
  expect((await ratesOf(olga, "LU"))?.rates[0]?.percent).toBe("16");
});

test("a market says if its prices include the tax", async ({ page }) => {
  const olga = await owner();
  const market = await newMarket(olga);
  const saved = async () => (await olga.shop.GET("/v1/admin/tax/markets/{market}", { params: { path: { market: market.id } } })).data;
  await signIn(page, olga, market.page);
  await expect(page.getByText("Nobody has said yet if the prices of this market include the tax")).toBeVisible();
  const change = page.getByRole("button", { name: "Change the tax settings" });
  const dialog = page.getByRole("dialog");
  await change.click();
  await dialog.getByLabel("Tax on shipping").selectOption("The rate of “standard”");
  await isUsable(page);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("definition").getByText("They include the tax")).toBeVisible();
  expect(await saved()).toMatchObject({ prices_include_tax: true, shipping_class: "standard" });
  await change.click();
  await dialog.getByLabel("Prices").selectOption("no");
  await dialog.getByLabel("Tax on shipping").selectOption("Like the goods, in proportion to their value");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("definition").getByText("They are without tax")).toBeVisible();
  expect(await saved()).toMatchObject({ prices_include_tax: false, shipping_class: null });
});

test("without the permission, tax is only shown", async ({ page }) => {
  await signIn(page, await withPermissions("catalog.view", "tax.view"), "/tax/countries");
  await expect(page.getByRole("heading", { name: "Tax" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Set the rates" })).toHaveCount(0);
  await page.goto("/catalog/markets/1");
  await expect(page.getByRole("heading", { name: "Tax" })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("button", { name: "Change the tax settings" })).toHaveCount(0);
  await page.goto("/tax/countries/FR");
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
});
