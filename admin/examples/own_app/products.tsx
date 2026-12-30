/** A list in pages, with a filter. */
import { ask, type Column, type components, shop, ShopForm, Table, Title, useShopForm } from "@ecomminux/admin/app";
import { useInfiniteQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { texts } from "./texts.ts";

type Listed = components["schemas"]["CatalogListedProduct"];

const columns: Column<Listed>[] = [
  { id: "name", title: texts.name, cell: (one) => one.name },
  { id: "state", title: texts.state, cell: (one) => one.state },
];

export function ProductsPage() {
  const [find, setFind] = useState("");
  const filter = useShopForm({ find: "" }, async (values) => setFind(values.find));
  const products = useInfiniteQuery({
    queryKey: ["products", find],
    queryFn: ({ pageParam }) => {
      const query = { limit: 50, ...(find ? { find } : {}), ...(pageParam ? { after: pageParam } : {}) };
      return ask(shop.GET("/v1/admin/catalog/products", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => products.data?.pages.flatMap((page) => page.items), [products.data]);
  return (
    <>
      <Title>{texts.products}</Title>
      <ShopForm of={filter}>
        <div className="filters">
          <filter.form.AppField name="find">{(field) => <field.TextField label={texts.name} type="search" />}</filter.form.AppField>
          <filter.form.Send>{texts.search}</filter.form.Send>
        </div>
      </ShopForm>
      <Table
        name={texts.products}
        columns={columns}
        lines={lines}
        empty={texts.empty}
        error={products.error}
        again={() => void products.refetch()}
        more={products.hasNextPage ? () => void products.fetchNextPage() : undefined}
        busy={products.isFetchingNextPage}
      />
    </>
  );
}
