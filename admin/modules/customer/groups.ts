import { askAll, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export const useGroups = () =>
  useQuery({
    queryKey: ["customer.groups"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/customer/groups", { params: { query: after ? { after } : {} } })),
  });
