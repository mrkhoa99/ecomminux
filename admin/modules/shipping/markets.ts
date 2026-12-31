import { askAll, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

/** For the currency and the countries of a market. */
export const useMarkets = () =>
  useQuery({
    queryKey: ["shipping.markets"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/catalog/markets", { params: { query: after ? { after } : {} } })),
  });
