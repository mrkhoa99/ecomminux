// Uses the client with a real shop. Needs `SHOP`, the program of the shop, and `DATABASE_URL` with an empty database.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { connect } from "@ecomminux/client";

const program = process.env["SHOP"] ?? "../../target/debug/ecomminux";
const address = "http://127.0.0.1:4390";
const files = mkdtempSync(join(tmpdir(), "client-"));
const env = { RUST_LOG: "error", ...process.env, ECOMMINUX_FILES: files };
const running = spawn(program, ["run", "--listen", "127.0.0.1:4390", "--ops-listen", "127.0.0.1:4391"], {
  env,
  stdio: ["ignore", "ignore", "inherit"],
});

let session: string | undefined;
const staff = connect({ address, key: () => session });
const buyer = connect({ address });

before(async () => {
  for (let tries = 0; ; tries++) {
    const ready = await fetch(`${address}/v1/kernel/description`).then((answer) => answer.ok, () => false);
    if (ready) break;
    assert.ok(tries < 300 && running.exitCode === null, "the shop does not start");
    await new Promise((go) => setTimeout(go, 200));
  }
  const text = execFileSync(program, ["add-owner", "--name", "Anna", "--email", "anna@example.com"], { env }).toString();
  const code = text.match(/[A-Za-z0-9_-]{30,}/)?.[0];
  assert.ok(code, text);
  const body = { code, password: "a horse and a mug" };
  const { data } = await staff.PUT("/v1/admin/access/password", { body });
  assert.ok(data && "session" in data && typeof data.session === "string", JSON.stringify(data));
  session = data.session;
});

after(() => {
  running.kill();
});

const mug = { name: "Mug", variants: [{ sku: "MUG" }] };

test("a change is done once, also if it is sent twice", async () => {
  const headers = { "Idempotency-Key": "one" };
  const first = await staff.POST("/v1/admin/catalog/products", { body: mug, headers });
  assert.equal(first.error, undefined);
  const again = await staff.POST("/v1/admin/catalog/products", { body: mug, headers });
  assert.deepEqual(again.data, first.data);
  assert.equal(again.response.headers.get("Idempotency-Replayed"), "true");
  // An ID is text, so no digit is lost.
  assert.equal(typeof first.data?.id, "string");
});

test("a list has pages", async () => {
  for (const name of ["Pan", "Sofa"]) {
    const body = { name, variants: [{ sku: name }] };
    const { error } = await staff.POST("/v1/admin/catalog/products", { body });
    assert.equal(error, undefined);
  }
  const names: string[] = [];
  let next: string | null = null;
  do {
    const query: { limit: number; after?: string } = next ? { limit: 2, after: next } : { limit: 2 };
    const { data } = await staff.GET("/v1/admin/catalog/products", { params: { query } });
    assert.ok(data);
    names.push(...data.items.map((item) => item.name));
    next = data.next;
  } while (next);
  assert.deepEqual(names.sort(), ["Mug", "Pan", "Sofa"]);
});

test("a refused request says why", async () => {
  const { data, error, response } = await staff.POST("/v1/admin/catalog/products", { body: { name: "", variants: [] } });
  assert.equal(data, undefined);
  assert.equal(response.status, 422);
  assert.equal(error?.code, "invalid_input");
  assert.ok(error?.problems?.some((problem) => problem.field === "name"));
  // @ts-expect-error A product needs its variants, and TypeScript knows it.
  const wrong = await staff.POST("/v1/admin/catalog/products", { body: { name: "Mug" } });
  assert.deepEqual(wrong.error?.problems?.map((one) => [one.field, one.code]), [["variants", "required"]]);
  const stranger = await buyer.GET("/v1/admin/catalog/products");
  assert.equal(stranger.response.status, 401);
});

test("a visitor is known again", async () => {
  const { data } = await buyer.POST("/v1/kernel/visitors");
  assert.ok(data);
  const known = connect({ address, visitor: data.visitor });
  const line = { params: { path: { channel: "nowhere" } }, body: { variant: "1", quantity: 1 } };
  const { error } = await known.POST("/v1/cart/channels/{channel}/lines", line);
  assert.equal(error?.status, 404);
  const unknown = await buyer.POST("/v1/cart/channels/{channel}/lines", line);
  assert.equal(unknown.error?.code, "visitor_required");
});

test("a file goes as it is", async () => {
  const dot = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
  const { data, error } = await staff.POST("/v1/admin/catalog/files/product_image", {
    params: { header: { "File-Name": "dot.png" } },
    body: new Blob([dot]),
  });
  assert.equal(error, undefined);
  assert.equal(data?.type, "image/png");
  assert.equal(data?.width, 1);
});
