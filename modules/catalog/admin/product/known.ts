/** What a product page needs to know about the shop. */
import { ask, askAll, type components, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export type Attribute = components["schemas"]["CatalogAttribute"];

export interface Known {
  attributes: readonly Attribute[];
  types: readonly components["schemas"]["CatalogProductType"][];
  deliveries: readonly components["schemas"]["CatalogListedKind"][];
}

export function useKnown() {
  return useQuery({
    queryKey: ["catalog.known"],
    queryFn: async (): Promise<Known> => {
      const page = (after: string | undefined) => ({ params: { query: after ? { after } : {} } });
      const [attributes, types, deliveries] = await Promise.all([
        askAll((after) => shop.GET("/v1/admin/catalog/attributes", page(after))),
        askAll((after) => shop.GET("/v1/admin/catalog/product-types", page(after))),
        askAll((after) => shop.GET("/v1/admin/catalog/delivery-kinds", page(after))),
      ]);
      return { attributes, types, deliveries };
    },
    // A form is open meanwhile, and must not lose a field.
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
}

/** Always the newest one, and never changed below somebody who is writing. */
export const productQuery = (id: string) => ({
  queryKey: ["catalog.product", id],
  queryFn: () => ask(shop.GET("/v1/admin/catalog/products/{id}", { params: { path: { id } } })),
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: 0,
});
