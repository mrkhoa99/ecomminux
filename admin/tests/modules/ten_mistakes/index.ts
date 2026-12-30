/** Ten pages with one mistake each, and a good one. `npm run look` and its agent must find them. */
import type { Module } from "@ecomminux/admin";

const page = (name: string, content: () => Promise<{ default: () => React.ReactNode }>) =>
  ({ address: `/ten_mistakes/${name}`, title: name, menu: false, content }) as const;
const one = (name: keyof typeof import("./pages.tsx")) => page(name, () => import("./pages.tsx").then((all) => ({ default: all[name] })));

export default {
  pages: [
    one("good"),
    one("mouse"),
    one("wide"),
    one("focus"),
    one("label"),
    one("dark"),
    one("long"),
    one("empty"),
    one("loading"),
    one("error"),
    one("order"),
  ],
} satisfies Module;
