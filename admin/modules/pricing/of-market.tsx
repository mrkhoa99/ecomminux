/** Says on the page of a market if something has no price there. */
import { ask, Loading, shop, Trouble } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { Market } from "../catalog/index.ts";
import { texts } from "./texts.ts";

export default function PricesOfMarket({ record }: { record: Market }) {
  const { data, error, refetch } = useQuery({
    queryKey: ["pricing.any-missing", record.id],
    // One is enough to know it.
    queryFn: () => ask(shop.GET("/v1/admin/pricing/markets/{market}/missing-prices", { params: { path: { market: record.id }, query: { limit: 1 } } })),
  });
  return (
    <section>
      <h2>{texts.title}</h2>
      {data ? null : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
      {data?.items.length === 0 ? <p>{texts.nothingMissing}</p> : null}
      {data?.items.length ? (
        <p>
          {texts.someMissing}{" "}
          <Link to="/pricing/missing" search={{ market: record.id }}>
            {texts.showMissing}
          </Link>
        </p>
      ) : null}
    </section>
  );
}
