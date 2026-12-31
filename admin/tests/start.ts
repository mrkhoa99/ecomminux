/** Starts a shop and the built admin. Needs an empty database in `DATABASE_URL`, and `npm run build` before. */
import { join } from "node:path";
import { preview } from "vite";
import { owner } from "./people.ts";
import { openShop } from "./selling.ts";
import { build, startShop } from "./shop.ts";

export default async function start() {
  const { files, stop } = await startShop(4490);
  await openShop((await owner()).shop);
  // The same admin with more modules, and the example of an app of one's own.
  const withModules = join(files, "admin");
  build(withModules, "examples/gift_cards,tests/modules/broken_parts,tests/modules/ten_mistakes");
  const ownApp = join(files, "own_app");
  build(ownApp, "", "examples/own_app/vite.config.ts");
  const websites = [
    await preview({ preview: { host: "127.0.0.1" } }),
    await preview({ build: { outDir: withModules }, preview: { host: "127.0.0.1", port: 4101 } }),
    await preview({ build: { outDir: ownApp }, preview: { host: "127.0.0.1", port: 4102 } }),
  ];
  return async () => {
    for (const website of websites) await website.close();
    stop();
  };
}
