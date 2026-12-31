/** What the shop knows about its stock. */
import { ask, askAll, type paths, shop, useMe } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export type OfVariant = paths["/v1/admin/inventory/products/{id}/levels"]["get"]["responses"][200]["content"]["application/json"]["variants"][number];
export type Level = OfVariant["levels"][number];

/** `version` is the one of the product, because new variants come with it. */
export const useLevels = (product: string, version = "") =>
  useQuery({
    queryKey: ["inventory.levels", product, version],
    queryFn: () => ask(shop.GET("/v1/admin/inventory/products/{id}/levels", { params: { path: { id: product } } })),
  });

export const useLocations = () =>
  useQuery({
    queryKey: ["inventory.locations"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/inventory/locations", { params: { query: after ? { after } : {} } })),
  });

/** For the names of the product and its colours or sizes. They have a permission of their own, so they can be missing. */
export function useProduct(id: string) {
  const { data: me } = useMe();
  const { data } = useQuery({
    queryKey: ["inventory.product", id],
    queryFn: () => ask(shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } })),
    enabled: !!me?.permissions.includes("catalog.view"),
  });
  return data;
}

type Values = { id: string; values: Record<string, string> };
/** Such as "Blue, Large". Empty for a product without choices. */
export const valuesOf = (variants: readonly Values[] | undefined, id: string) => Object.values(variants?.find((one) => one.id === id)?.values ?? {}).join(", ");

/** Staff can count less than orders hold. Then nothing is left, and not less than nothing. */
export const left = ({ quantity, reserved }: Pick<Level, "quantity" | "reserved">) => Math.max(0, quantity - reserved);

/** All locations together, or nothing if nobody has counted the variant anywhere. */
export function together(levels: readonly Level[]) {
  if (levels.length === 0) return undefined;
  const sum = (of: (level: Level) => number) => levels.reduce((all, one) => all + of(one), 0);
  return { quantity: sum((one) => one.quantity), reserved: sum((one) => one.reserved), left: sum(left) };
}
