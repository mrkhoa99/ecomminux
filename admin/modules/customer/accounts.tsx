/** The list of customers. What somebody looks for is in the address of the page, so it is there again after going back. */
import { ask, type Column, shop, ShopForm, showTime, Table, Title, useColumns, useShopForm } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { useMemo } from "react";
import { useGroups } from "./groups.ts";
import type { Customer, CustomerFilter } from "./index.ts";
import { texts } from "./texts.ts";

const clean = ({ email, group }: CustomerFilter): CustomerFilter => ({ ...(email ? { email } : {}), ...(group ? { group } : {}) });

function Filters({ filter, change }: { filter: CustomerFilter; change: (filter: CustomerFilter) => void }) {
  const { data: groups } = useGroups();
  const own = useShopForm({ email: filter.email ?? "", group: filter.group ?? "" }, async (values) => change(values));
  const { AppField, Send } = own.form;
  const choices = [{ value: "", label: texts.allGroups }, ...(groups ?? []).map(({ id, name }) => ({ value: id, label: name }))];
  return (
    <ShopForm of={own}>
      <div className="filters">
        <AppField name="email">{(field) => <field.TextField label={texts.email} hint={texts.emailHint} type="search" spellCheck={false} />}</AppField>
        <AppField name="group">{(field) => <field.ChoiceField label={texts.group} choices={choices} />}</AppField>
        <Send>{texts.search}</Send>
      </div>
    </ShopForm>
  );
}

export default function CustomersPage() {
  const search: Record<string, unknown> = useSearch({ strict: false });
  const navigate = useNavigate();
  // An address can have a number where the API wants a text.
  const text = (name: string) => (search[name] === undefined ? "" : String(search[name]));
  const filter = clean({ email: text("email"), group: text("group") });
  const { data: groups } = useGroups();
  const customers = useInfiniteQuery({
    queryKey: ["customer.accounts", filter],
    queryFn: ({ pageParam }) => {
      const query = { ...filter, limit: 50, ...(pageParam ? { after: pageParam } : {}) };
      return ask(shop.GET("/v1/admin/customer/accounts", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => customers.data?.pages.flatMap((page) => page.items), [customers.data]);
  const columns = useMemo(
    (): Column<Customer>[] => [
      {
        id: "name",
        title: texts.name,
        cell: (one) => (
          <Link to="/customer/accounts/$id" params={{ id: one.id }}>
            {one.name}
          </Link>
        ),
      },
      { id: "email", title: texts.email, cell: (one) => one.email },
      { id: "group", title: texts.group, cell: (one) => groups?.find((other) => other.id === one.group)?.name ?? one.group },
      { id: "since", title: texts.since, cell: (one) => showTime(one.created_at) },
    ],
    [groups],
  );
  const all = useColumns("customer.accounts.columns", columns);
  return (
    <>
      <Title>{texts.title}</Title>
      <Filters key={JSON.stringify(filter)} filter={filter} change={(next) => void navigate({ to: "/customer/accounts", search: clean(next) })} />
      <Table
        name={texts.title}
        columns={all}
        lines={lines}
        empty={texts.empty}
        error={customers.error}
        again={() => void customers.refetch()}
        more={customers.hasNextPage ? () => void customers.fetchNextPage() : undefined}
        busy={customers.isFetchingNextPage}
      />
    </>
  );
}
