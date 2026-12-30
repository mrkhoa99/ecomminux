/** Staff for the tests, made in the real shop. */
import { execFileSync } from "node:child_process";
import { createHmac, randomUUID } from "node:crypto";
import { expect, type Page } from "@playwright/test";
import { connect, type Shop } from "@ecomminux/client";

const program = process.env["SHOP"] ?? "../target/debug/ecomminux";
export const password = "a horse and a mug";

export interface Person {
  name: string;
  email: string;
  id: string;
  /** The shop, as this person. */
  shop: Shop;
}

function operator(...words: string[]): string {
  return execFileSync(program, words, { env: { RUST_LOG: "error", ...process.env } }).toString();
}

const address = () => process.env["SHOP_ADDRESS"] ?? "";

/** The code of the link in an invitation. */
export function newOwner(): { name: string; email: string; id: string; code: string } {
  const name = `Olga ${randomUUID().slice(0, 8)}`;
  const email = `${randomUUID()}@example.com`;
  const [id = "", code = ""] = operator("add-owner", "--name", name, "--email", email).split("\n");
  return { name, email, id, code };
}

export const newCode = (email: string) => operator("staff-code", "--email", email).trim().split("\n").at(-1) ?? "";

async function choosePassword(code: string): Promise<Shop> {
  const { data } = await connect({ address: address() }).PUT("/v1/admin/access/password", { body: { code, password } });
  if (!data || !("session" in data)) throw new Error("no session");
  const { session } = data;
  return connect({ address: address(), key: session });
}

export async function owner(): Promise<Person> {
  const { code, ...person } = newOwner();
  return { ...person, shop: await choosePassword(code) };
}

/** Somebody with one role that has only these permissions. */
export async function withPermissions(...permissions: string[]): Promise<Person> {
  const { shop } = await owner();
  const name = `Ben ${randomUUID().slice(0, 8)}`;
  const email = `${randomUUID()}@example.com`;
  const role = await shop.POST("/v1/admin/access/roles", { body: { name, permissions } });
  if (!role.data) throw new Error(JSON.stringify(role.error));
  const added = await shop.POST("/v1/admin/access/staff", { body: { name, email, roles: [role.data] } });
  if (!added.data) throw new Error(JSON.stringify(added.error));
  return { name, email, id: added.data, shop: await choosePassword(newCode(email)) };
}

export async function enterPassword(page: Page, person: { email: string }, text = password) {
  await page.getByLabel("Email address").fill(person.email);
  await page.getByLabel("Password").fill(text);
  await page.getByRole("button", { name: "Sign in" }).click();
}

export async function signIn(page: Page, person: Person, path = "/") {
  await page.goto(path);
  await enterPassword(page, person);
  await expect(page.getByText(person.name, { exact: true })).toBeVisible();
}

/** What the app on the phone shows, by RFC 6238. */
export function phoneCode(secret: string, now = Date.now()): string {
  const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const plain = secret.replace(/[\s=]/g, "");
  const bits = [...plain].map((one) => letters.indexOf(one).toString(2).padStart(5, "0")).join("");
  const key = Buffer.from((bits.match(/.{8}/g) ?? []).map((one) => Number.parseInt(one, 2)));
  const time = Buffer.alloc(8);
  time.writeBigUInt64BE(BigInt(Math.floor(now / 30_000)));
  const hash = createHmac("sha1", key).update(time).digest();
  const at = (hash.at(-1) ?? 0) & 15;
  return String((hash.readUInt32BE(at) & 0x7fffffff) % 1_000_000).padStart(6, "0");
}
