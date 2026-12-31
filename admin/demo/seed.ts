/** Fills an empty shop with made-up products and a month of orders. Only for a demo: it changes the times of orders in the database. */
import { execFileSync } from "node:child_process";
import type { Browser } from "@playwright/test";
import type { Shop } from "@ecomminux/client";
import { buy, openShop } from "../tests/selling.ts";
import { draw } from "./draw.ts";

async function done<T>(asked: Promise<{ data?: T; error?: unknown }>): Promise<T> {
  const { data, error } = await asked;
  if (error !== undefined) throw new Error(JSON.stringify(error));
  return data as T;
}
type Colors = readonly [string, string, string];
const products: { name: string; shape: string; colors: Colors; price: string; choices?: string[] }[] = [
  { name: "Oak serving board", shape: "board", colors: ["#c08f5a", "#7d5630", "#efe6da"], price: "42.00" },
  { name: "Wool blanket", shape: "blanket", colors: ["#7f97b2", "#4c627c", "#e4eaf1"], price: "89.00" },
  { name: "Table lamp", shape: "lamp", colors: ["#e9c46a", "#4a4a42", "#f1efe4"], price: "64.00" },
  { name: "Beeswax candle", shape: "candle", colors: ["#e6c27a", "#8a6428", "#f5eedf"], price: "14.50" },
  { name: "Tall vase", shape: "vase", colors: ["#5f8f83", "#2f574d", "#e0ece8"], price: "48.00" },
  { name: "Soup bowl", shape: "bowl", colors: ["#b9674a", "#7a3c27", "#f3e5de"], price: "18.00" },
  { name: "Dinner plate", shape: "plate", colors: ["#dfe5e8", "#6d8390", "#c9d6dc"], price: "22.00" },
  { name: "Espresso mug", shape: "mug", colors: ["#3f3f46", "#1f1f24", "#e4e4e8"], price: "16.00" },
  { name: "Stoneware mug", shape: "mug", colors: ["#3f6ea5", "#25466d", "#dfe9f3"], price: "24.00", choices: ["Blue", "Sand", "Moss"] },
];

export interface Shown {
  name: string;
  variants: string[];
}

export async function seed(shop: Shop, browser: Browser, database: (sql: string) => void): Promise<Shown[]> {
  const location = await openShop(shop);
  const [market] = (await done(shop.GET("/v1/admin/catalog/markets"))).items;
  const [channel] = (await done(shop.GET("/v1/admin/catalog/channels"))).items;
  if (!market || !channel) throw new Error("no market");
  const zone = { version: market.version, time_zone: "America/New_York" };
  await done(shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id: market.id } }, body: zone }));
  await done(shop.PATCH("/v1/admin/catalog/channels/{channel}", { params: { path: { channel: "default" } }, body: { version: channel.version, name: "Fern & Kiln" } }));
  const shown: Shown[] = [];
  for (const { name, shape, colors, price, choices } of products) {
    const sku = name.toUpperCase().replaceAll(" ", "-");
    const options = choices ? [{ name: "Colour", values: choices }] : [];
    const variants = choices ? choices.map((one) => ({ sku: `${sku}-${one.toUpperCase()}`, values: { Colour: one } })) : [{ sku, values: {} }];
    const { id } = await done(shop.POST("/v1/admin/catalog/products", { body: { name, options, variants } }));
    const params = { path: { id } };
    const picture = new Blob([new Uint8Array(await draw(browser, shape, colors))], { type: "image/png" });
    const header = { "File-Name": `${shape}.png` };
    const photo = await done(shop.POST("/v1/admin/catalog/files/product_image", { params: { header }, body: picture }));
    const { version } = await done(shop.GET("/v1/admin/catalog/products/{id}/images", { params }));
    await done(shop.PUT("/v1/admin/catalog/products/{id}/images", { params, body: { version, images: [{ file: photo.id, text: `A drawing: ${name}` }] } }));
    const product = await done(shop.GET("/v1/admin/catalog/products/{id}", { params }));
    await done(shop.PUT("/v1/admin/catalog/products/{id}/state", { params, body: { version: product.version, state: "active" } }));
    const ids = product.variants.map((one) => one.id);
    const amount = { amount: price, currency: "USD" };
    await done(shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params: { path: { market: market.id } }, body: { prices: ids.map((variant) => ({ variant, price: amount })) } }));
    await done(shop.PUT("/v1/admin/shipping/weights", { body: { weights: ids.map((variant) => ({ variant, grams: 400 })) } }));
    await done(shop.POST("/v1/admin/inventory/locations/{id}/changes", { params: { path: { id: location } }, body: { changes: ids.map((variant) => ({ variant, change: 500 })), reason: "other" } }));
    shown.push({ name, variants: ids });
  }
  // The same orders each time. Later days and better products come more often.
  let number = 7;
  const random = (end: number) => (number = (number * 16807) % 2147483647) % end;
  const popular = [8, 8, 8, 5, 5, 3, 3, 7, 6, 4, 0, 2, 1];
  for (let n = 0; n < 70; n++) {
    const wanted = new Set([popular[random(popular.length)] ?? 0, ...(random(3) === 0 ? [popular[random(popular.length)] ?? 0] : [])]);
    const lines = [...wanted].map((one) => ({ variant: shown[one]?.variants[random(shown[one]?.variants.length ?? 1)] ?? "", quantity: 1 + random(3) }));
    await buy(lines, { name: `Guest ${n + 1}`, email: `guest${n + 1}@example.com`, ...(n % 17 === 16 ? { token: "decline" } : {}) });
  }
  // The newest five stay today. The others go back up to 30 days, more of them to the last days, and all to the daytime of the shop.
  database(`UPDATE sales.purchase p SET created_at = moved.at, finished_at = moved.at + interval '1 minute'
    FROM (SELECT id, (date_trunc('day', now() AT TIME ZONE 'America/New_York')
        - make_interval(days => 1 + floor(29 * power((n - 6) / 64.0, 1.3))::int, hours => -9, mins => -((id * 37) % 600)::int)) AT TIME ZONE 'America/New_York' AS at
      FROM (SELECT id, row_number() OVER (ORDER BY id DESC) AS n FROM sales.purchase) AS numbered WHERE n > 5) AS moved
    WHERE moved.id = p.id`);
  return shown;
}

/** Runs SQL in the container of the database. */
export const inContainer = (container: string, name: string) => (sql: string) =>
  void execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-d", name, "-v", "ON_ERROR_STOP=1", "-qc", sql], { stdio: ["ignore", "inherit", "inherit"] });
