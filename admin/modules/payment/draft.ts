/** What staff write about the payment methods of a market, and the request for it. */
import type { paths } from "@ecomminux/admin";

export type Methods = paths["/v1/admin/payment/markets/{market}"]["get"]["responses"][200]["content"]["application/json"];
export type Provider = paths["/v1/admin/payment/providers"]["get"]["responses"][200]["content"]["application/json"]["providers"][number];

export interface Line {
  provider: string;
  name: string;
  instructions: string;
  days: string;
}

export const begin = (read: Methods | null) => ({
  methods: read?.methods.map((one): Line => ({ provider: one.provider, name: one.name, instructions: one.instructions ?? "", days: one.days ? String(one.days) : "" })) ?? [],
});

/** A new one has the first provider that is not used yet. Without one, nothing can be added. */
export function newLine(providers: readonly Provider[], lines: readonly Line[]): Line | undefined {
  const free = providers.find((one) => !lines.some((line) => line.provider === one.provider));
  return free && { provider: free.provider, name: "", instructions: "", days: "" };
}

/** What is no number of days becomes 0, which the shop refuses. */
export const toMethods = (lines: readonly Line[]) =>
  lines.map(({ provider, name, instructions, days }) => ({
    provider,
    name,
    ...(instructions.trim() ? { instructions } : {}),
    ...(days.trim() ? { days: /^\d{1,9}$/.test(days.trim()) ? Number(days) : 0 } : {}),
  }));
