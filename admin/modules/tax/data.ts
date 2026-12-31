import { askAll, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export const useCountries = () =>
  useQuery({
    queryKey: ["tax.countries"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/tax/countries", { params: { query: after ? { after } : {} } })),
  });
