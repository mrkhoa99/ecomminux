/** What the shop knows about the variants of a product and their weights. */
import { ask, askAll, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import type { Product } from "../catalog/index.ts";

export type Variant = Product["variants"][number];

export const useProduct = (id: string) =>
  useQuery({
    queryKey: ["shipping.product", id],
    queryFn: () => ask(shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } })),
  });

/** The kinds of delivery where nothing is shipped, such as a download. */
export const useNotShipped = () =>
  useQuery({
    queryKey: ["shipping.not-shipped"],
    queryFn: async () => {
      const all = await askAll((after) => shop.GET("/v1/admin/catalog/delivery-kinds", { params: { query: after ? { after } : {} } }));
      return all.filter((one) => !one.shipped).map((one) => one.name);
    },
  });

/** The IDs are in the address of the request, and servers limit its length. */
const AT_ONCE = 200;

/** Gives the grams of each variant that has a weight. */
export const useWeights = (variants: readonly string[] | undefined) =>
  useQuery({
    queryKey: ["shipping.weights", variants],
    queryFn: async () => {
      const all = variants ?? [];
      const parts = Array.from({ length: Math.ceil(all.length / AT_ONCE) }, (_, part) => all.slice(part * AT_ONCE, (part + 1) * AT_ONCE));
      const found = await Promise.all(parts.map((part) => ask(shop.GET("/v1/admin/shipping/weights", { params: { query: { variants: part.join(",") } } }))));
      return new Map(found.flatMap(({ weights }) => weights.map((one) => [one.variant, one.grams] as const)));
    },
    enabled: !!variants,
  });

/** Such as "TS-S, Blue, Large". */
export const nameOf = ({ sku, values }: Variant) => [sku, ...Object.values(values)].join(", ");
