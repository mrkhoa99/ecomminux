/** The list of products. What somebody looks for is in the address, so it can be sent to others, and is there again after going back. */
import { ask, askAll, type Column, type components, Picture, Place, shop, ShopForm, Table, Title, useColumns, useMe, useShopForm } from "@ecomminux/admin";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { useMemo } from "react";
import type { ProductFilter } from "./index.ts";
import { texts } from "./texts.ts";

type Listed = components["schemas"]["CatalogListedProduct"];

const columns: Column<Listed>[] = [
  { id: "picture", title: texts.picture, cell: (one) => <Picture image={one.image} size="small" /> },
  {
    id: "name",
    title: texts.name,
    cell: (one) => (
      <Link to="/catalog/products/$id" params={{ id: one.id }}>
        {one.name}
      </Link>
    ),
  },
  { id: "state", title: texts.state, cell: (one) => texts.states[one.state as keyof typeof texts.states] ?? one.state },
];

/** Only what is filled in. An SKU finds one product, and the API takes no name or type with it. */
function clean(filter: ProductFilter): ProductFilter {
  const { find, type, ...others } = filter;
  const all = others.sku ? others : { ...others, find, type };
  return Object.fromEntries(Object.entries(all).filter(([, value]) => value !== undefined && value !== ""));
}

function Filters({ filter, change }: { filter: ProductFilter; change: (part: ProductFilter) => void }) {
  const types = useQuery({
    queryKey: ["catalog.product-types"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/catalog/product-types", { params: { query: after ? { after } : {} } })),
  });
  const { find = "", sku = "", state = "", type = "" } = filter;
  const own = useShopForm({ find, sku, state: state as string, type }, async (values) => change(values as ProductFilter));
  const { AppField, Send } = own.form;
  const states = Object.entries(texts.states).map(([value, label]) => ({ value, label }));
  return (
    <ShopForm of={own}>
      <div className="filters">
        <AppField name="find">{(field) => <field.TextField label={texts.name} type="search" />}</AppField>
        <AppField name="sku">{(field) => <field.TextField label={texts.sku} hint={texts.skuHint} type="search" spellCheck={false} />}</AppField>
        <AppField name="state">
          {(field) => <field.ChoiceField label={texts.state} choices={[{ value: "", label: texts.notArchived }, ...states]} />}
        </AppField>
        <AppField name="type">
          {(field) => (
            <field.ChoiceField
              label={texts.type}
              choices={[{ value: "", label: texts.allTypes }, ...(types.data ?? []).map(({ id, name }) => ({ value: id, label: name }))]}
            />
          )}
        </AppField>
        <Send>{texts.search}</Send>
      </div>
    </ShopForm>
  );
}

export default function ProductsPage() {
  const { data: me } = useMe();
  const search: Record<string, unknown> = useSearch({ strict: false });
  const navigate = useNavigate();
  // An address can have a number where the API wants a text.
  const filter: ProductFilter = clean(Object.fromEntries(Object.entries(search).map(([name, value]) => [name, String(value)])));
  const sign = JSON.stringify(filter);
  const change = (part: ProductFilter) => void navigate({ to: "/catalog/products", search: clean({ ...filter, ...part }) });
  const products = useInfiniteQuery({
    queryKey: ["catalog.products", filter],
    queryFn: ({ pageParam }) => {
      const query = { ...filter, limit: 50, ...(pageParam ? { after: pageParam } : {}) };
      return ask(shop.GET("/v1/admin/catalog/products", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => products.data?.pages.flatMap((page) => page.items), [products.data]);
  const all = useColumns("catalog.products.columns", columns);
  return (
    <>
      <Title>{texts.title}</Title>
      {me?.permissions.includes("catalog.edit") ? (
        <p>
          <Link className="button main" to="/catalog/products/new">
            {texts.add}
          </Link>
        </p>
      ) : null}
      <Filters key={sign} filter={filter} change={change} />
      <Place name="catalog.products.filters" filter={filter} change={change} />
      <Table
        name={texts.title}
        columns={all}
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
