/** All pages for people who are signed in, in the order of the menu. They come from the modules. */
import { lazy } from "react";
import { modules } from "virtual:modules";
import { inLanguage } from "../texts/index.ts";

export const pages = modules
  .flatMap(({ module }) => module.pages ?? [])
  .map((page) => ({ ...page, title: inLanguage(page.title), Content: lazy(page.content) }))
  .sort((a, b) => Number(a.menu ?? 100) - Number(b.menu ?? 100));
export type OwnPage = (typeof pages)[number];
