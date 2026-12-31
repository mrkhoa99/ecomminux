/** A market of its own for a test, so that tests do not disturb each other. */
import { randomUUID } from "node:crypto";
import { expect } from "@playwright/test";
import type { Person } from "./people.ts";

export async function newMarket({ shop }: Person, countries: string[] = []) {
  const code = `m_${randomUUID().slice(0, 8)}`;
  const { data, error } = await shop.POST("/v1/admin/catalog/markets", { body: { code, name: `Market ${code}`, currency: "EUR", countries } });
  expect(error).toBeUndefined();
  return { code, id: data?.id ?? "", version: data?.version ?? "", page: `/catalog/markets/${data?.id}` };
}
