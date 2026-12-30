import type { Words } from "../places.ts";
import { en } from "./en.ts";

export type Texts = typeof en;

/** To add a language, copy `en.ts`, translate it and add it here. TypeScript says what is missing. */
const languages: Readonly<Record<string, Texts>> = { en };

const wanted = typeof navigator === "undefined" ? [] : navigator.languages;
const short = (tag: string) => tag.split("-")[0] ?? "";

/** With the region, such as `en-GB`, because the form of dates depends on it. */
export const region = wanted.find((one) => short(one) in languages) ?? "en";
export const language = short(region);
export const texts: Texts = languages[language] ?? en;

/** For the texts of a module: `const texts = choose({ en: {...}, de: {...} })`. */
export function choose<Own>(all: { en: Own } & Readonly<Record<string, Own>>): Own {
  return all[language] ?? all.en;
}
export const inLanguage = (words: Words) => (typeof words === "string" ? words : choose<string>(words));
