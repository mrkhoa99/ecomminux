/** What the shop knows about its prices. */
import { ask, askAll, type paths, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export type OfVariant = paths["/v1/admin/pricing/products/{id}/base-prices"]["get"]["responses"][200]["content"]["application/json"]["variants"][number];
export type Market = paths["/v1/admin/catalog/markets"]["get"]["responses"][200]["content"]["application/json"]["items"][number];

/** `version` is the one of the product, because new variants come with it. */
export const usePrices = (product: string, version = "") =>
  useQuery({
    queryKey: ["pricing.prices", product, version],
    queryFn: () => ask(shop.GET("/v1/admin/pricing/products/{id}/base-prices", { params: { path: { id: product } } })),
  });

export const useMarkets = () =>
  useQuery({
    queryKey: ["pricing.markets"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/catalog/markets", { params: { query: after ? { after } : {} } })),
  });

export const useProduct = (id: string) =>
  useQuery({
    queryKey: ["pricing.product", id],
    queryFn: () => ask(shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } })),
  });

/** Such as "TS-S, Blue, Large". */
export function nameOf({ id, sku }: Pick<OfVariant, "id" | "sku">, variants: readonly { id: string; values: Record<string, string> }[] | undefined) {
  return [sku, ...Object.values(variants?.find((one) => one.id === id)?.values ?? {})].join(", ");
}
