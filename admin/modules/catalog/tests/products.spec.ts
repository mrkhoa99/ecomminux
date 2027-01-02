import { randomUUID } from "node:crypto";
import { expect, isUsable, test } from "../../../tests/check.ts";
import { owner, type Person, signIn, withPermissions } from "../../../tests/people.ts";

const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);
const own = () => randomUUID().slice(0, 8);

async function add({ shop }: Person, name: string, skus = [own()]) {
  const options = skus.length > 1 ? [{ name: "Size", values: skus.map((_, n) => `Size ${n}`) }] : [];
  const variants = skus.map((sku, n) => ({ sku, values: skus.length > 1 ? { Size: `Size ${n}` } : {} }));
  const { data, error } = await shop.POST("/v1/admin/catalog/products", { body: { name, options, variants } });
  if (!data) throw new Error(JSON.stringify(error));
  return data.id;
}
async function read({ shop }: Person, id: string) {
  const { data } = await shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } });
  if (!data) throw new Error("no product");
  return data;
}

test("products are found by name, SKU and state, also after going back", async ({ page }) => {
  const olga = await owner();
  const word = own();
  const sku = own();
  await add(olga, `Crème cup ${word}`, [sku]);
  for (let n = 0; n < 3; n++) await add(olga, `Plate ${n} ${word}`);
  await signIn(page, olga, "/catalog/products");
  const lines = page.getByRole("table").getByRole("link");
  await page.getByLabel("Name").fill(`${word} pla`);
  await page.keyboard.press("Enter");
  await expect(lines).toHaveText([`Plate 0 ${word}`, `Plate 1 ${word}`, `Plate 2 ${word}`]);
  await expect(page).toHaveURL(new RegExp(`find=${word}`));
  await isUsable(page);
  await lines.nth(1).click();
  await expect(page.getByRole("heading", { name: `Plate 1 ${word}` })).toBeVisible();
  await page.goBack();
  await expect(lines).toHaveCount(3);
  await expect(page.getByLabel("Name")).toHaveValue(`${word} pla`);
  await page.getByLabel("State").selectOption("Active");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page.getByText("No product fits.")).toBeVisible();
  // One exact product, whatever else is filled in.
  await page.getByLabel("State").selectOption("All but archived");
  await page.getByLabel("SKU").fill(sku.toUpperCase());
  await page.getByRole("button", { name: "Search" }).click();
  await expect(lines).toHaveText([`Crème cup ${word}`]);
});

test("a shirt with six variants and an image", async ({ page }) => {
  const olga = await owner();
  const name = `Shirt ${own()}`;
  const sku = own().toUpperCase();
  await signIn(page, olga, "/catalog/products");
  await page.getByRole("link", { name: "Add a product" }).click();
  await page.getByLabel("Name", { exact: true }).fill(name);
  for (const [n, option, values] of [[0, "Size", "S, M, L"], [1, "Colour", "Blue, Red"]] as const) {
    await page.getByRole("button", { name: "Add an option" }).click();
    await page.getByLabel("Name of the option").nth(n).fill(option);
    await page.getByLabel("More values").nth(n).fill(values);
  }
  await page.getByLabel("SKUs begin with").fill(sku);
  await page.getByRole("button", { name: "Make all combinations" }).click();
  await expect(page.getByText("6 variants")).toBeVisible();
  await isUsable(page);
  await page.getByRole("button", { name: "Save as a draft" }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  await expect(page.getByText("State: Draft")).toBeVisible();
  const id = page.url().split("/").at(-1) ?? "";
  const saved = await read(olga, id);
  expect(saved.variants.map((one) => one.sku)).toContain(`${sku}-M-RED`);
  expect(saved.variants).toHaveLength(6);

  await page.locator("input[type=file]").setInputFiles([
    { name: "vorne ü.png", mimeType: "image/png", buffer: png },
    { name: "back.png", mimeType: "image/png", buffer: png },
  ]);
  const images = page.getByRole("region", { name: "Images" });
  await expect(images.getByRole("listitem")).toHaveCount(2);
  await images.getByLabel("What it shows").nth(1).fill("The back");
  await images.getByRole("button", { name: "Save the text" }).nth(1).click();
  await expect.poll(async () => (await read(olga, id)).images.items[1]?.text).toBe("The back");
  // The page takes no click while it still reads what was saved.
  await expect(images.getByRole("img", { name: "The back" })).toBeVisible();
  await images.getByRole("button", { name: "Move image 2 to the front" }).click();
  await expect.poll(async () => (await read(olga, id)).images.items[0]?.text).toBe("The back");
  await expect(images.getByRole("img").first()).toHaveAttribute("alt", "The back");
  // It is really there: the web server passes it on.
  await expect.poll(() => images.getByRole("img").first().evaluate((one: HTMLImageElement) => one.naturalWidth)).toBeGreaterThan(0);
  await isUsable(page);
  await images.getByRole("button", { name: "Remove image 2" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
  await expect(images.getByRole("listitem")).toHaveCount(1);
  await page.getByLabel("Description").fill("Soft");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Put on sale" }).click();
  await expect(page.getByText("State: Active")).toBeVisible();
  expect(await read(olga, id)).toMatchObject({ state: "active", description: "Soft" });
  // The state has changed the version, and the form goes on with it.
  await page.getByLabel("Description").fill("Very soft");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(async () => (await read(olga, id)).description).toBe("Very soft");
});

test("a taken SKU is shown at its variant, and nothing else is lost", async ({ page }) => {
  const olga = await owner();
  const taken = own();
  await add(olga, "Mug", [taken]);
  const id = await add(olga, "Shirt", [own(), own(), own()]);
  await signIn(page, olga, `/catalog/products/${id}`);
  await page.getByLabel("Name", { exact: true }).fill("New name");
  // Only this variant is sent, so it is the first one in the request, and the third on the page.
  const third = page.getByLabel("SKU, line 3");
  await third.fill(taken);
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(third).toHaveAttribute("aria-invalid", "true");
  await expect(third).toBeFocused();
  await expect(page.getByLabel("SKU, line 1")).toHaveAttribute("aria-invalid", "false");
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("New name");
  await isUsable(page);
  await third.fill(own());
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  expect((await read(olga, id)).name).toBe("New name");
});

test("two people change the same product", async ({ page }) => {
  const olga = await owner();
  const id = await add(olga, "Shirt");
  await signIn(page, olga, `/catalog/products/${id}`);
  await page.getByLabel("Description").fill("Mine");
  const { version } = await read(olga, id);
  const path = { params: { path: { id } } };
  await olga.shop.PATCH("/v1/admin/catalog/products/{id}", { ...path, body: { version, name: "Theirs" } });
  // An image has nothing to do with it, and must not hide it.
  await page.locator("input[type=file]").setInputFiles({ name: "a.png", mimeType: "image/png", buffer: png });
  await expect(page.getByRole("region", { name: "Images" }).getByRole("listitem")).toHaveCount(1);
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("Somebody else has changed this product")).toBeVisible();
  await expect(page.getByLabel("Description")).toHaveValue("Mine");
  expect(await read(olga, id)).toMatchObject({ name: "Theirs", description: "" });
  await page.getByRole("button", { name: "Load the new version" }).click();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("Theirs");
  await expect(page.getByText("Somebody else has changed")).toBeHidden();
  await page.getByLabel("Description").fill("Mine again");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  expect(await read(olga, id)).toMatchObject({ name: "Theirs", description: "Mine again" });
});

test("leaving a page with changes asks first", async ({ page }) => {
  const olga = await owner();
  const id = await add(olga, "Shirt");
  await signIn(page, olga, `/catalog/products/${id}`);
  await page.getByRole("link", { name: "Start" }).click();
  await expect(page.getByRole("heading", { name: "Start" })).toBeVisible();
  await page.goBack();
  await page.getByLabel("Description").fill("Mine");
  await page.getByRole("link", { name: "Start" }).click();
  const dialog = page.getByRole("dialog", { name: "Leave without saving?" });
  await dialog.getByRole("button", { name: "Stay here" }).click();
  await expect(page.getByLabel("Description")).toHaveValue("Mine");
  await page.getByRole("link", { name: "Start" }).click();
  await dialog.getByRole("button", { name: "Leave" }).click();
  await expect(page.getByRole("heading", { name: "Start" })).toBeVisible();
});

test("somebody who may only look can change nothing", async ({ page }) => {
  const olga = await owner();
  const id = await add(olga, "Shirt");
  await signIn(page, await withPermissions("catalog.view"), `/catalog/products/${id}`);
  await expect(page.getByLabel("Name", { exact: true })).toBeDisabled();
  await expect(page.getByLabel("SKU, line 1")).toBeDisabled();
  for (const name of ["Save", "Put on sale", "Archive", "Add images"]) {
    await expect(page.getByRole("button", { name, exact: true })).toBeHidden();
  }
  await page.goto("/catalog/products");
  await expect(page.getByRole("table")).toBeVisible();
  await expect(page.getByRole("link", { name: "Add a product" })).toBeHidden();
});

test("a product of a type, with its attributes", async ({ page }) => {
  const olga = await owner();
  const name = own();
  const [material, seasons, weight] = [`m${name}`, `s${name}`, `w${name}`];
  const choices = [{ code: "summer", name: "Summer" }, { code: "winter", name: "Winter" }];
  const attribute = (body: object) => olga.shop.POST("/v1/admin/catalog/attributes", { body: body as never });
  await attribute({ code: material, name: "Material", owner: "product", kind: "text", max_length: 50 });
  await attribute({ code: seasons, name: "Seasons", owner: "product", kind: "choices", choices });
  await attribute({ code: weight, name: "Weight", owner: "variant", kind: "number", unit: "kg", min: "0.1", decimals: 2 });
  const body = { name: `Shoes ${name}`, attributes: [material, seasons, weight], options: [{ name: "Size", values: ["41", "42"] }] };
  const type = await olga.shop.POST("/v1/admin/catalog/product-types", { body });
  expect(type.error).toBeUndefined();
  await signIn(page, olga, "/catalog/products/new");
  await page.getByLabel("Name", { exact: true }).fill("Boot");
  await page.getByLabel("Product type").selectOption(`Shoes ${name}`);
  await expect(page.getByLabel("Name of the option")).toHaveValue("Size");
  await page.getByLabel("Material").fill("Leather");
  await page.getByRole("checkbox", { name: "Winter" }).check();
  await page.getByLabel("SKUs begin with").fill(name);
  await page.getByRole("button", { name: "Make all combinations" }).click();
  await page.getByRole("button", { name: `Attributes of ${name.toUpperCase()}-42` }).click();
  await page.getByRole("dialog").getByLabel("Weight").fill("0.01");
  await isUsable(page);
  await page.getByRole("dialog").getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Save as a draft" }).click();
  const more = page.getByRole("button", { name: `Attributes of ${name.toUpperCase()}-42` });
  await expect(more).toBeFocused();
  await more.click();
  const input = page.getByRole("dialog").getByLabel("Weight");
  await expect(input).toHaveAttribute("aria-invalid", "true");
  await input.fill("1.25");
  await page.getByRole("dialog").getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Save as a draft" }).click();
  await expect(page.getByRole("heading", { name: "Boot" })).toBeVisible();
  const saved = await read(olga, page.url().split("/").at(-1) ?? "");
  expect(saved.attributes).toEqual({ [material]: "Leather", [seasons]: ["winter"] });
  expect(saved.variants[1]?.attributes).toEqual({ [weight]: "1.25" });
});

test("a phone is wide enough for products", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  const olga = await owner();
  const id = await add(olga, "Shirt", [own(), own()]);
  await signIn(page, olga);
  // A saved product has its prices and its stock too.
  for (const [path, tables] of [["/catalog/products", 1], ["/catalog/products/new", 1], [`/catalog/products/${id}`, 4]] as const) {
    await page.goto(path);
    await expect(page.getByRole("table")).toHaveCount(tables);
    const tooWide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    expect(tooWide, path).toBeLessThanOrEqual(0);
  }
});

test("archiving asks first, and an archived product is locked", async ({ page }) => {
  const olga = await owner();
  const id = await add(olga, "Shirt");
  await signIn(page, olga, `/catalog/products/${id}`);
  await page.getByRole("button", { name: "Archive" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Archive" }).click();
  await expect(page.getByText("State: Archived")).toBeVisible();
  await expect(page.getByLabel("Name", { exact: true })).toBeDisabled();
  await page.getByRole("button", { name: "Restore as a draft" }).click();
  await expect(page.getByLabel("Name", { exact: true })).toBeEnabled();
});

test("1,000 variants stay fast, and a problem far below is shown", async ({ page }) => {
  const olga = await owner();
  const start = own();
  const taken = own();
  await add(olga, "Mug", [taken]);
  const options = [{ name: "A", values: Array.from({ length: 200 }, (_, n) => `a${n}`) }, { name: "B", values: ["1", "2", "3", "4", "5"] }];
  const variants = Array.from({ length: 1000 }, (_, n) => ({ sku: `${start}-${n}`, values: { A: `a${n % 200}`, B: String(Math.floor(n / 200) + 1) } }));
  const { data } = await olga.shop.POST("/v1/admin/catalog/products", { body: { name: "Large", options, variants } });
  await signIn(page, olga, `/catalog/products/${data?.id}`);
  await expect(page.getByText("1000 variants")).toBeVisible();
  const table = page.getByRole("region", { name: "Variants" });
  expect(await table.getByRole("row").count()).toBeLessThan(50);
  const last = page.getByLabel("SKU, line 1000", { exact: true });
  await expect(async () => {
    await table.evaluate((one) => one.scrollTo(0, one.scrollHeight));
    await expect(last).toBeVisible({ timeout: 300 });
  }).toPass();
  await last.fill(taken);
  await table.evaluate((one) => one.scrollTo(0, 0));
  await expect(last).toBeHidden();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(last).toBeFocused();
  await expect(last).toHaveAttribute("aria-invalid", "true");
});

test("a text in the address that looks like a number stays as it is", async ({ page }) => {
  const olga = await owner();
  // Reads as 2.3723e+62, and other texts lose a zero or digits at the end.
  const number = `${Math.floor(Math.random() * 90_000) + 10_000}e58`;
  await add(olga, `Mug ${number}`);
  await signIn(page, olga, `/catalog/products?find=${number}`);
  await expect(page.getByRole("link", { name: `Mug ${number}` })).toBeVisible();
  for (const text of ["1.10", "007", "12345678901234567890", "42", "true"]) {
    await page.goto(`/catalog/products?find=${text}`);
    await expect(page.getByLabel("Name", { exact: true })).toHaveValue(text);
  }
  // The admin writes such a text with quotes into the address.
  await page.getByLabel("Name", { exact: true }).fill(number);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("link", { name: `Mug ${number}` })).toBeVisible();
  await page.reload();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue(number);
});

test.describe("with the example module", () => {
  test.use({ baseURL: "http://127.0.0.1:4101", expected: "a mistake on purpose" });

  test("a module adds one part of each kind to the pages of products", async ({ page }) => {
    const olga = await owner();
    const word = own();
    const id = await add(olga, `Mug ${word}`);
    await add(olga, `Plate ${word}`);
    await signIn(page, olga, `/catalog/products?find=${word}`);
    await expect(page.getByRole("row", { name: `Mug ${word}` }).getByRole("cell").last()).toHaveText("Yes");
    await expect(page.getByRole("row", { name: `Plate ${word}` }).getByRole("cell").last()).toHaveText("No");
    await page.getByRole("button", { name: "Only mugs" }).click();
    await expect(page).toHaveURL(/find=mug/);
    await page.goto(`/catalog/products/${id}`);
    await expect(page.getByText(`None were sold for Mug ${word}, which has 1 variants.`)).toBeVisible();
    await page.getByRole("button", { name: "Make a gift card" }).click();
    await expect(page.getByText(`A card for Mug ${word}`)).toBeVisible();
    await page.getByLabel("Text on the gift card").fill("Enjoy");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  });
});
