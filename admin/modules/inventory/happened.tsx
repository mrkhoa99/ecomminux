/** What has happened with a variant, and which orders wait for it. */
import { ask, type Column, type components, shop, showTime, Table } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useMemo } from "react";
import { texts } from "./texts.ts";

type Reservation = components["schemas"]["InventoryListedReservation"];
type Change = components["schemas"]["InventoryListedChange"];
type Entry = components["schemas"]["AuditEntry"];

/** Reads a list in pages. `page` gives one of them. */
function usePages<Item>(key: readonly string[], page: (query: { limit: number; after?: string }) => Promise<{ items: Item[]; next: string | null }>) {
  const all = useInfiniteQuery({
    queryKey: key,
    queryFn: ({ pageParam }) => page(pageParam ? { limit: 20, after: pageParam } : { limit: 20 }),
    initialPageParam: "",
    getNextPageParam: (one) => one.next,
  });
  const lines = useMemo(() => all.data?.pages.flatMap((one) => one.items), [all.data]);
  return {
    lines,
    error: all.error,
    again: () => void all.refetch(),
    more: all.hasNextPage ? () => void all.fetchNextPage() : undefined,
    busy: all.isFetchingNextPage,
  };
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

const orderLink = (id: string, mayOpen: boolean) =>
  mayOpen ? (
    <Link to="/sales/orders/$id" params={{ id }}>
      {texts.orderOf(id)}
    </Link>
  ) : (
    texts.orderOf(id)
  );

interface HeldProps {
  variant: string;
  location: string;
  name: string;
  mayOpen: boolean;
}
export function Held({ variant, location, name, mayOpen }: HeldProps) {
  const held = usePages(["inventory.held", variant, location], (query) =>
    ask(shop.GET("/v1/admin/inventory/locations/{id}/variants/{variant}/reservations", { params: { path: { id: location, variant }, query } })),
  );
  const columns = useMemo(
    (): Column<Reservation>[] => [
      { id: "order", title: texts.order, cell: (one) => orderLink(one.order, mayOpen) },
      { id: "pieces", title: texts.held, cell: (one) => one.quantity, isNumber: true },
    ],
    [mayOpen],
  );
  return (
    <Section title={texts.heldAt(name)}>
      <Table name={texts.heldAt(name)} columns={columns} empty="–" {...held} />
    </Section>
  );
}

const signed = (change: number) => (change > 0 ? `+${change}` : String(change));

export function History({ variant, nameOf, mayOpen }: { variant: string; nameOf: (id: string) => string; mayOpen: boolean }) {
  const history = usePages(["inventory.history", variant], (query) =>
    ask(shop.GET("/v1/admin/inventory/variants/{variant}/changes", { params: { path: { variant }, query } })),
  );
  const columns = useMemo(
    (): Column<Change>[] => [
      { id: "time", title: texts.time, cell: (one) => showTime(one.at) },
      { id: "location", title: texts.location, cell: (one) => nameOf(one.location) },
      { id: "change", title: texts.change, cell: (one) => signed(one.change), isNumber: true },
      { id: "after", title: texts.after, cell: (one) => one.quantity, isNumber: true },
      { id: "reason", title: texts.reason, cell: (one) => texts.reasons[one.reason] ?? one.reason },
      { id: "note", title: texts.note, cell: (one) => (one.order ? orderLink(one.order, mayOpen) : (one.note ?? "–")) },
    ],
    [nameOf, mayOpen],
  );
  return (
    <Section title={texts.history}>
      <Table name={texts.history} columns={columns} empty={texts.nothingHappened} {...history} />
    </Section>
  );
}

/** An agent or an app works for somebody, and both count. */
const person = ({ caller, caller_name, staff_name }: Entry) => {
  const tool = caller_name ?? caller;
  return staff_name && staff_name !== tool ? texts.withHelp(tool, staff_name) : tool;
};
const people: Column<Entry>[] = [
  { id: "time", title: texts.time, cell: (one) => showTime(one.ended_at) },
  { id: "person", title: texts.person, cell: person },
  { id: "did", title: texts.did, cell: (one) => texts.commands[one.command] ?? one.command },
];

export function Who({ variant }: { variant: string }) {
  const entries = usePages(["inventory.who", variant], (query) =>
    ask(shop.GET("/v1/admin/audit/entries", { params: { query: { ...query, record: `inventory.variant:${variant}` } } })),
  );
  return (
    <Section title={texts.who}>
      <p className="hint">{texts.whoHint}</p>
      <Table name={texts.who} columns={people} empty={texts.nobody} {...entries} />
    </Section>
  );
}
