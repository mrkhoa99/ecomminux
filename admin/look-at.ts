/**
 * Opens a page in a browser in each of its states, makes a picture of each, and says what can be measured. Whether the page looks
 * good, somebody must say who sees the pictures. `look.ts` is the command.
 */
import { mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import type { BrowserContext, Page, Route } from "@playwright/test";

/** What is changed for each picture. Every one begins with a new page. */
export const states = ["normal", "keyboard", "phone", "dark", "long texts", "empty", "loading", "error"] as const;
export type State = (typeof states)[number];

export interface Finding {
  state: State;
  what: string;
  /** The picture on which it can be seen. */
  picture: string;
}
export interface Looked {
  pictures: { state: State; file: string }[];
  findings: Finding[];
  /** What the tab key reaches, in this order. */
  keyboard: string[];
  /** Without a request, the last three states show nothing new. */
  requests: string[];
}
export interface Wish {
  /** Such as `/gift_cards`. */
  address: string;
  /** Names of buttons, links or tabs that are clicked before each picture, for example to open a dialog. */
  click?: readonly string[];
  /** The folder for the pictures. It is emptied. */
  folder: string;
}

const long = `A very long text ${"thathasnospaceanywhere".repeat(5)} and more words after it`;
const texts = new Set(["name", "title", "label", "description", "email"]);

function lengthen(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(lengthen);
  if (!value || typeof value !== "object") return value;
  return Object.fromEntries(
    Object.entries(value).map(([name, one]) => [name, texts.has(name) && typeof one === "string" ? long : lengthen(one)]),
  );
}

/** Changes what the shop answers when the page reads something. The page still knows who is signed in. */
async function change(page: Page, state: State, requests: Set<string>) {
  await page.route("**/v1/admin/**", async (route: Route) => {
    const request = route.request();
    const { pathname } = new URL(request.url());
    if (request.method() !== "GET" || pathname === "/v1/admin/access/me") return route.continue();
    requests.add(pathname);
    if (state === "loading") return;
    if (state === "error") {
      const problem = { title: "Error", status: 500, detail: "The shop has made a mistake.", code: "internal", request_id: "a-request" };
      return route.fulfill({ status: 500, json: problem });
    }
    if (state !== "empty" && state !== "long texts") return route.continue();
    const answer = await route.fetch();
    if (!answer.headers()["content-type"]?.includes("json")) return route.fulfill({ response: answer });
    const data: unknown = await answer.json();
    if (state === "long texts") return route.fulfill({ response: answer, json: lengthen(data) });
    const isList = !!data && typeof data === "object" && "items" in data;
    return route.fulfill({ response: answer, json: isList ? { ...data, items: [], next: null } : data });
  });
}

/** What does not fit. A table that can be moved sideways may be wider. */
const tooWide = (page: Page) =>
  page.evaluate(() => {
    const name = (one: Element) => `<${one.tagName.toLowerCase()}> “${(one.textContent ?? "").trim().slice(0, 40)}”`;
    const canMove = (one: Element | null): boolean =>
      !!one && one !== document.body && (/auto|scroll/.test(getComputedStyle(one).overflowX) || canMove(one.parentElement));
    const found: string[] = [];
    const wide = document.documentElement.scrollWidth - innerWidth;
    if (wide > 0) {
      const all = [...document.body.querySelectorAll("*")].filter((one) => one.getBoundingClientRect().right > innerWidth + 1 && !canMove(one));
      found.push(`the page is ${wide} pixels wider than the screen, because of ${all.at(-1) ? name(all.at(-1)!) : "something"}`);
    }
    for (const one of document.querySelectorAll("main *, dialog *")) {
      const style = getComputedStyle(one);
      const hasText = [...one.childNodes].some((node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim());
      if (!hasText || style.display === "inline" || one.clientWidth <= 1 || canMove(one)) continue;
      if (one.scrollWidth <= one.clientWidth + 1) continue;
      if (style.overflowX === "visible") found.push(`the text of ${name(one)} is wider than its box`);
      else if (style.textOverflow !== "ellipsis") found.push(`the text of ${name(one)} is cut off`);
    }
    return found;
  });

/** Presses the tab key until everything was reached once. */
async function useKeyboard(page: Page): Promise<{ reached: string[]; wrong: string[] }> {
  const wrong = new Set<string>();
  const reached: string[] = [];
  await page.evaluate(() => {
    const own = window as unknown as { looked: { all: Set<Element>; last: Element | null; parts: number; before: string; look: (one: Element) => string; name: (one: Element) => string } };
    own.looked = {
      all: new Set(),
      last: null,
      parts: 0,
      before: "",
      // How it looks, to compare it with and without the focus.
      look: (one) => {
        const { outline, outlineStyle, boxShadow, border, backgroundColor, textDecoration, color } = getComputedStyle(one);
        return JSON.stringify([outlineStyle === "none" ? "" : outline, boxShadow, border, backgroundColor, textDecoration, color]);
      },
      name: (one) => {
        const label = one.getAttribute("aria-label") ?? (one as HTMLInputElement).labels?.[0]?.textContent ?? one.textContent ?? "";
        return `<${one.tagName.toLowerCase()}> “${label.trim().slice(0, 60)}”`;
      },
    };
    // A title or a button can have the focus already. The tab key goes on from where a removed element was, so this begins at the top.
    const top = document.createElement("span");
    top.tabIndex = -1;
    (document.querySelector("dialog[open]") ?? document.body).prepend(top);
    top.focus();
    top.remove();
  });
  for (let presses = 0; presses < 300; presses++) {
    await page.keyboard.press("Tab");
    const now = await page.evaluate(() => {
      const { looked } = window as unknown as { looked: { all: Set<Element>; last: Element | null; parts: number; before: string; look: (one: Element) => string; name: (one: Element) => string } };
      const one = document.activeElement;
      const unseen: string[] = [];
      // Now that the focus has gone on, the one before looks as it does without it.
      if (looked.last && looked.last !== one && looked.last.isConnected && looked.look(looked.last) === looked.before) unseen.push(looked.name(looked.last));
      if (!one || one === document.body) return { end: "all" as const, unseen };
      // A dialog with only one button keeps the focus there, and may.
      // A date has several parts, and the tab key goes through them: at most day, month, year, hour, minute, AM or PM, and the calendar.
      if (one === looked.last && one.matches("input[type=date], input[type=time], input[type=datetime-local]") && ++looked.parts < 7) return { end: undefined, unseen };
      looked.parts = one === looked.last ? looked.parts : 0;
      if (one === looked.last) return { end: one.closest("dialog") ? ("all" as const) : ("stuck" as const), unseen, name: looked.name(one) };
      if (looked.all.has(one)) return { end: "all" as const, unseen };
      looked.all.add(one);
      looked.last = one;
      looked.before = looked.look(one);
      return { end: undefined, unseen, name: looked.name(one) };
    });
    for (const name of now.unseen) wrong.add(`nobody can see that ${name} has the focus`);
    if (now.end === "stuck") wrong.add(`the tab key does not leave ${now.name}`);
    if (now.end) break;
    if (now.name) reached.push(now.name);
  }
  const others = await page.evaluate(() => {
    const { looked } = window as unknown as { looked: { all: Set<Element>; name: (one: Element) => string } };
    const found: string[] = [];
    // A dialog keeps the keyboard inside.
    const dialog = document.querySelector("dialog[open]");
    for (const one of (dialog ?? document).querySelectorAll<HTMLElement>("*")) {
      if (one.tabIndex > 0) found.push(`${looked.name(one)} has a position of its own in the order of the tab key`);
      // React keeps there what happens with a click.
      const key = Object.keys(one).find((name) => name.startsWith("__reactProps$"));
      const props = key ? (one as unknown as Record<string, { onClick?: unknown }>)[key] : undefined;
      const isShown = one.checkVisibility() && one.getClientRects().length > 0;
      const canReach = looked.all.has(one) || [...looked.all].some((other) => one.contains(other));
      if (props?.onClick && isShown && !canReach && !one.matches(":disabled, dialog")) found.push(`${looked.name(one)} can be clicked, but the keyboard does not reach it`);
    }
    return found;
  });
  for (const one of others) wrong.add(one);
  return { reached, wrong: [...wrong] };
}

const says = (page: Page, role: "status" | "alert") =>
  page.evaluate((role) => [...document.querySelectorAll(`[role=${role}], [aria-busy=true]`)].some((one) => one.checkVisibility()), role);

/** What the page says beside its titles, fields and buttons. */
const words = (page: Page) =>
  page.evaluate(() => {
    const copy = document.querySelector("main")?.cloneNode(true) as HTMLElement | undefined;
    copy?.querySelectorAll("h1, h2, h3, form, button, thead, a.button").forEach((one) => one.remove());
    return copy?.textContent?.trim() ?? "";
  });

interface One {
  picture: string;
  findings: Finding[];
  keyboard: string[];
  /** What the page says beside its titles, fields and buttons. */
  words: string;
}

async function lookOnce(context: BrowserContext, state: State, { address, click = [], folder }: Wish, requests: Set<string>): Promise<One> {
  const page = await context.newPage();
  const picture = join(folder, `${state.replace(" ", "-")}.png`);
  const findings: Finding[] = [];
  const find = (what: string) => findings.push({ state, what, picture });
  const problems: string[] = [];
  let keyboard: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error" && !message.text().startsWith("Failed to load resource")) problems.push(message.text());
  });
  try {
    await page.setViewportSize(state === "phone" ? { width: 360, height: 740 } : { width: 1280, height: 800 });
    await page.emulateMedia({ colorScheme: state === "dark" ? "dark" : "light", reducedMotion: "reduce" });
    await change(page, state, requests);
    await page.goto(address);
    await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 10_000 }).catch(() => find("there is no title (h1) after 10 seconds"));
    // Without an answer, the network is never quiet.
    if (state !== "loading") await page.waitForLoadState("networkidle", { timeout: 10_000 }).catch(() => undefined);
    await page.waitForTimeout(300);
    for (const name of click) {
      const control = page.getByRole("button", { name }).or(page.getByRole("link", { name })).or(page.getByRole("tab", { name }));
      const isThere = await control.first().click({ timeout: 3_000 }).then(() => true, () => false);
      // Without data, a button of a line is not there.
      if (!isThere && !["empty", "loading", "error"].includes(state)) find(`“${name}” cannot be clicked`);
      await page.waitForTimeout(300);
    }
    if (state === "keyboard") {
      const { reached, wrong } = await useKeyboard(page);
      keyboard = reached;
      wrong.forEach(find);
    }
    if (state === "loading" && !(await says(page, "status"))) find("while the shop has not answered, the page does not say so");
    if (state === "error" && !(await says(page, "alert"))) find("the shop has refused, and the page does not say so");
    for (const one of await tooWide(page)) find(one);
    if (state !== "keyboard") {
      const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
      for (const { help, nodes } of violations) find(`${help}: ${nodes.map((node) => node.html.slice(0, 120)).slice(0, 3).join(" ")}`);
    }
    for (const one of new Set(problems)) find(`the browser writes an error: ${one.slice(0, 300)}`);
    await page.screenshot({ path: picture, fullPage: true });
    return { picture, findings, keyboard, words: await words(page) };
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await page.close();
  }
}

export async function lookAt(context: BrowserContext, wish: Wish): Promise<Looked> {
  rmSync(wish.folder, { recursive: true, force: true });
  mkdirSync(wish.folder, { recursive: true });
  const requests = new Set<string>();
  // The first one says whether the page asks the shop something. The others do not wait for each other.
  const normal = await lookOnce(context, "normal", wish, requests);
  const others = states.filter((state) => state !== "normal" && (requests.size > 0 || !["empty", "loading", "error"].includes(state)));
  const all = [normal];
  for (let from = 0; from < others.length; from += 4) {
    all.push(...(await Promise.all(others.slice(from, from + 4).map((state) => lookOnce(context, state, wish, requests)))));
  }
  const seen = (["normal", ...others] as const).map((state, place) => ({ state, one: all[place] as One }));
  const empty = seen.find(({ state }) => state === "empty")?.one;
  // A form reads lists too, and does not need to say that they are empty. So only if the page has said something before.
  if (empty && !empty.words && normal.words) {
    empty.findings.push({ state: "empty", what: "with nothing to show, the page does not say so", picture: empty.picture });
  }
  return {
    pictures: seen.map(({ state, one }) => ({ state, file: one.picture })),
    findings: seen.flatMap(({ one }) => one.findings),
    keyboard: seen.flatMap(({ one }) => one.keyboard),
    requests: [...requests],
  };
}
