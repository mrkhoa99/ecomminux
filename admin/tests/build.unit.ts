import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { gzipSync } from "node:zlib";
import { showMoney, showTime } from "../src/show.ts";
import { headers } from "../vite.config.ts";

const read = (file: string) => readFileSync(new URL(`../dist/${file}`, import.meta.url));

test("the first page is small", () => {
  const manifest = JSON.parse(read(".vite/manifest.json").toString());
  const files = new Set<string>();
  const add = (name: string) => {
    const { file, css = [], imports = [] } = manifest[name];
    for (const one of [file, ...css]) files.add(one);
    imports.forEach(add);
  };
  add("index.html");
  add("src/pages/start.tsx");
  const bytes = [...files].reduce((sum, file) => sum + gzipSync(read(file)).length, 0);
  console.log(`${Math.round(bytes / 1000)} kB`);
  assert.ok(bytes < 300_000, `${bytes} bytes`);
});

test("the licences of the libraries are there", () => {
  const text = read("licences.txt").toString();
  for (const name of ["react", "react-dom", "@tanstack/react-query", "@tanstack/react-router", "openapi-fetch", "uqr"]) {
    assert.match(text, new RegExp(`^${name} \\d`, "m"));
  }
  assert.ok(!text.includes("has no text of its licence"), "a library without the text of its licence");
});

test("money and times", () => {
  const large = { amount: "90071992547409931.05", currency: "EUR" };
  assert.equal(showMoney(large, "en"), "€90,071,992,547,409,931.05");
  assert.equal(showMoney({ amount: "1200", currency: "JPY" }, "en"), "¥1,200");
  assert.equal(showTime("2026-12-31T23:30:00Z", "Asia/Tokyo", "en"), "Jan 1, 2027, 8:30 AM");
  assert.equal(showTime("2026-12-31T23:30:00Z", "Europe/Paris", "en"), "Jan 1, 2027, 12:30 AM");
});

test("the web server of the image and the guide have the rules that the tests use", () => {
  const texts = ["../nginx.conf.template", "../../docs/guides/run-the-admin.md"];
  for (const file of texts) {
    const text = readFileSync(new URL(file, import.meta.url), "utf8");
    for (const [name, value] of Object.entries(headers)) {
      assert.ok(text.includes(`add_header ${name} "${value}" always;`), `${file}: ${name}`);
    }
  }
});
