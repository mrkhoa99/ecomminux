/** Every test looks at the console too: a page that breaks the content security policy writes there. */
import AxeBuilder from "@axe-core/playwright";
import { test as base, expect, type Page } from "@playwright/test";

/** Where an app has what the tests for signing in need. */
export interface Site {
  /** A list, for people with the permission. */
  list: { at: string; title: string; permission: string };
  /** A page with a field for text. */
  text: { at: string; label: string };
}
export const ours: Site = {
  list: { at: "/access/staff", title: "Staff", permission: "access.manage" },
  text: { at: "/components", label: "Text" },
};
export const ownApp: Site = {
  list: { at: "/products", title: "Products", permission: "catalog.view" },
  text: { at: "/products", label: "Name" },
};

export const test = base.extend<{ console: undefined; expected: string; site: Site }>({
  site: [ours, { option: true }],
  /** A text in the errors that a test makes on purpose. */
  expected: ["", { option: true }],
  console: [
    async ({ page, expected }, use) => {
      const problems: string[] = [];
      page.on("pageerror", (error) => problems.push(String(error)));
      page.on("console", (message) => {
        // The browser writes each refused request there, and tests do this on purpose.
        const isAnswer = message.text().startsWith("Failed to load resource");
        const isExpected = !!expected && message.text().includes(expected);
        if (message.type() === "error" && !isAnswer && !isExpected) problems.push(message.text());
      });
      await use(undefined);
      expect(problems).toEqual([]);
    },
    { auto: true },
  ],
});

export async function isUsable(page: Page) {
  const tags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
  const { violations } = await new AxeBuilder({ page }).withTags(tags).analyze();
  expect(violations.map((one) => `${one.id}: ${one.nodes.map((node) => node.html).join(" ")}`)).toEqual([]);
}

export { expect };
