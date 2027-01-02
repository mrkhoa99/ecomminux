/** Starts a shop in which nobody has done anything, and the built admin. Needs an empty database in `DATABASE_URL`, and `npm run build` before. */
import { preview } from "vite";
import { startShop } from "../shop.ts";

export default async function start() {
  const { stop } = await startShop(4590);
  const website = await preview({ preview: { host: "127.0.0.1", port: 4593 } });
  return async () => {
    await website.close();
    stop();
  };
}
