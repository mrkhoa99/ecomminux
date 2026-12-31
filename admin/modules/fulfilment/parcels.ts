/** What has left for an order, and what is still to send. */
import { ask, askAll, shop, useMe, type paths } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { texts } from "./texts.ts";

type Parcels = paths["/v1/admin/fulfilment/orders/{order}/parcels"]["get"]["responses"][200]["content"]["application/json"];
export type Parcel = Parcels["parcels"][number];
export type ToSend = Parcels["to_send"][number];

export const useParcels = (order: string) =>
  useQuery({
    queryKey: ["fulfilment.parcels", order],
    queryFn: () => ask(shop.GET("/v1/admin/fulfilment/orders/{order}/parcels", { params: { path: { order } } })),
  });

/** The names of locations have a permission of their own. Without it, or until they are there, their number is shown. */
export function useNameOfPlace(): (id: string) => string {
  const { data: me } = useMe();
  const { data } = useQuery({
    queryKey: ["fulfilment.locations"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/inventory/locations", { params: { query: after ? { after } : {} } })),
    enabled: !!me?.permissions.includes("inventory.view"),
  });
  return (id) => data?.find((one) => one.id === id)?.name ?? texts.place(id);
}

/** An empty field is left out, because the shop wants a text or nothing. */
export const labels = ({ carrier, tracking }: { carrier: string; tracking: string }) => ({
  ...(carrier.trim() ? { carrier } : {}),
  ...(tracking.trim() ? { tracking } : {}),
});
