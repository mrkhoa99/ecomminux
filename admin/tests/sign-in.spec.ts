/** The same tests are for our admin and for the example of an app of one's own. */
import { expect, isUsable, test } from "./check.ts";
import { enterPassword, newCode, newOwner, owner, password, phoneCode, signIn, withPermissions } from "./people.ts";

test("staff sign in, and stay so in a new tab until they sign out", async ({ page, context, site }) => {
  const olga = await owner();
  await page.goto("/");
  await isUsable(page);
  await enterPassword(page, olga, "a wrong password");
  await expect(page.getByText("The address or the password is wrong")).toBeVisible();
  await expect(page.getByLabel("Password")).toBeFocused();
  await expect(page.getByLabel("Email address")).toHaveValue(olga.email);
  await enterPassword(page, olga);
  await expect(page.getByText(`Hello ${olga.name}`)).toBeVisible();
  await isUsable(page);

  const tab = await context.newPage();
  await tab.goto(site.list.at);
  await expect(tab.getByRole("heading", { name: site.list.title })).toBeVisible();
  const key = await page.evaluate(() => JSON.parse(localStorage.getItem("ecomminux.session") ?? "").key as string);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(tab.getByRole("heading", { name: "Sign in" })).toBeVisible();
  const me = await fetch(`${process.env["SHOP_ADDRESS"]}/v1/admin/access/me`, { headers: { Authorization: `Bearer ${key}` } });
  expect(me.status).toBe(401);
});

test("the keyboard is enough", async ({ page }) => {
  const olga = await owner();
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.type(olga.email);
  await page.keyboard.press("Tab");
  await page.keyboard.type(password);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Start" })).toBeFocused();
});

test("a sign-in that ends keeps the page and the text", async ({ page, site }) => {
  const olga = await owner();
  await signIn(page, olga, site.text.at);
  const text = page.getByLabel(site.text.label, { exact: true });
  await text.fill("half a sentence");
  // The shop ends it, for example because an owner has done so.
  await page.evaluate(async () => {
    const { key } = JSON.parse(localStorage.getItem("ecomminux.session") ?? "");
    await fetch("/v1/admin/access/sessions", { method: "DELETE", headers: { Authorization: `Bearer ${key}` } });
  });
  // A new look at a page asks the shop.
  await page.waitForTimeout(5_100);
  await page.evaluate(() => dispatchEvent(new Event("visibilitychange")));
  const dialog = page.getByRole("dialog", { name: "Your sign-in has ended" });
  await expect(dialog).toBeVisible();
  await isUsable(page);
  await enterPassword(page, olga);
  await expect(dialog).toBeHidden();
  await expect(text).toHaveValue("half a sentence");
});

test("a phone or a spare code is the second step", async ({ page }) => {
  const olga = await owner();
  const phone = await olga.shop.POST("/v1/admin/second_step/setups", { body: {} });
  expect(phone.error).toBeUndefined();
  const setup = phone.data;
  if (!setup) throw new Error("no setup");
  // The app of the phone is known here, so the first sign-in asks only for the code.
  const active = await olga.shop.PUT("/v1/admin/second_step/phone", { body: { code: phoneCode(setup.secret) } });
  expect(active.error).toBeUndefined();
  await page.goto("/");
  await enterPassword(page, olga);
  const code = page.getByLabel("Code from your phone");
  await code.fill("000000");
  // A message above the form must not be there for a moment either, because a screen reader reads it at once.
  await page.evaluate(() => {
    const look = () => document.querySelector("[role=alert]") && document.body.setAttribute("data-alerted", "");
    new MutationObserver(look).observe(document.body, { childList: true, subtree: true });
  });
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.locator(".problem")).toBeVisible();
  await expect(page.locator("body[data-alerted]")).toHaveCount(0);
  await isUsable(page);
  await code.fill(setup.spare_codes[0] ?? "");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText(`Hello ${olga.name}`)).toBeVisible();
});

test("a role that needs a phone sets it up during the sign-in", async ({ page }) => {
  const olga = await owner();
  const ben = await withPermissions("inventory.view");
  const role = (await ben.shop.GET("/v1/admin/access/me")).data?.roles[0]?.id ?? "";
  // Only for this role, because the other tests use the same shop.
  for (const [name, value] of [["second_step.roles", role], ["second_step.needed_for", "roles"]] as const) {
    // The tests of the other app may have saved one before.
    const { data } = await olga.shop.GET("/v1/admin/setting/settings");
    const version = data?.settings.find((one) => one.name === name)?.values.find((one) => one.place === null)?.version ?? null;
    const body = { value, version };
    const { error } = await olga.shop.PUT("/v1/admin/setting/settings/{name}", { params: { path: { name } }, body });
    expect(error).toBeUndefined();
  }
  // The first answer is lost, or the shop says no.
  await page.route("**/second_step/setups", (route) => route.abort(), { times: 1 });
  await page.goto("/");
  await enterPassword(page, ben);
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("img", { name: "Picture for the app on your phone" })).toBeVisible();
  await expect(page.locator(".codes li")).toHaveCount(10);
  await isUsable(page);
  const secret = await page.locator(".secret").innerText();
  await page.getByLabel("Code from your phone").fill(phoneCode(secret));
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText(`Hello ${ben.name}`)).toBeVisible();
});

test("too many attempts are explained", async ({ page }) => {
  const problem = { title: "x", status: 429, detail: "x", code: "too_many_requests", request_id: "x" };
  await page.route("**/access/sessions", (route) =>
    route.fulfill({ status: 429, headers: { "Retry-After": "90" }, json: problem }),
  );
  await page.goto("/");
  await enterPassword(page, { email: "a@example.com" });
  await expect(page.getByRole("alert")).toContainText("Wait 2 minutes");
});

test("an invitation leads to a password and into the admin", async ({ page }) => {
  const { code, name } = newOwner();
  await page.goto(`/password#${code}`);
  await isUsable(page);
  await page.getByLabel("New password").fill("short");
  await page.getByRole("button", { name: "Save and sign in" }).click();
  await expect(page.getByLabel("New password")).toBeFocused();
  await expect(page.getByLabel("New password")).toHaveAttribute("aria-invalid", "true");
  await page.getByLabel("New password").fill(password);
  await page.getByRole("button", { name: "Save and sign in" }).click();
  await expect(page.getByText(`Hello ${name}`)).toBeVisible();
  expect(page.url()).not.toContain(code);
});

test("a forgotten password", async ({ page }) => {
  const olga = await owner();
  await page.goto("/");
  await page.getByRole("link", { name: "I have forgotten my password" }).click();
  await isUsable(page);
  await page.getByLabel("Email address").fill(olga.email);
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("heading", { name: "Look into your emails" })).toBeVisible();
  await page.goto(`/password#${newCode(olga.email)}`);
  await page.getByLabel("New password").fill("another horse and a mug");
  await page.getByRole("button", { name: "Save and sign in" }).click();
  await expect(page.getByText(`Hello ${olga.name}`)).toBeVisible();
  await page.goto("/password");
  await expect(page.getByText("This link is not complete")).toBeVisible();
});

test("everybody sees only what they may do", async ({ page, site }) => {
  const ben = await withPermissions("inventory.view");
  await signIn(page, ben);
  await expect(page.getByRole("link", { name: "Start" })).toBeVisible();
  await expect(page.getByRole("link", { name: site.list.title })).toHaveCount(0);
  await page.goto(site.list.at);
  await expect(page.getByRole("heading", { name: "You may not see this page" })).toBeVisible();
  await expect(page.getByText(site.list.permission)).toBeVisible();
  await page.goto("/nothing-here");
  await expect(page.getByRole("heading", { name: "There is no such page" })).toBeVisible();
});
