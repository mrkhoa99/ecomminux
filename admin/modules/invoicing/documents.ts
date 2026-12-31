import { ask, type paths, shop } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";

export type Document = paths["/v1/admin/invoicing/orders/{order}/documents"]["get"]["responses"][200]["content"]["application/json"]["documents"][number];

const EVERY = 2_000;
const TIMES = 5;
/** A confirmed order gets an invoice. If it is cancelled after that, it gets a credit note too. */
const isComing = (found: Document[], state?: string) => (state === "confirmed" && found.length === 0) || (state === "cancelled" && found.length === 1);

/**
 * The shop writes a document a moment after the order has changed. So with the `state` of the order, it is asked for a few times, until it is
 * there. Each state begins to count again.
 */
export const useDocuments = (order: string, state?: string) =>
  useQuery({
    queryKey: ["invoicing.documents", order, state],
    queryFn: async () => (await ask(shop.GET("/v1/admin/invoicing/orders/{order}/documents", { params: { path: { order } } }))).documents,
    refetchInterval: ({ state: { data, dataUpdateCount } }) => (data && isComing(data, state) && dataUpdateCount < TIMES ? EVERY : false),
  });
