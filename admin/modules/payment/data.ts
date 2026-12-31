import { ask, askIfThere, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

/** `null` if nobody has chosen any. */
export const useMethods = (market: string) =>
  useQuery({
    queryKey: ["payment.methods", market],
    queryFn: () => askIfThere(shop.GET("/v1/admin/payment/markets/{market}", { params: { path: { market } } })),
  });

export const useProviders = () =>
  useQuery({
    queryKey: ["payment.providers"],
    queryFn: async () => (await ask(shop.GET("/v1/admin/payment/providers"))).providers,
  });
