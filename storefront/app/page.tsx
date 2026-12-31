import { ProductCard } from "../components/card.tsx";
import { channel, shop } from "../components/shop.ts";

export default async function Home() {
  const { data } = await shop.GET("/v1/search/products", { params: { query: { channel, limit: 48 } }, cache: "no-store" });
  return (
    <>
      <h1>Things for your table and your home</h1>
      {data?.items.length ? (
        <div className="products">
          {data.items.map((one) => (
            <ProductCard key={one.id} product={one} />
          ))}
        </div>
      ) : (
        <p>There is nothing to buy at the moment.</p>
      )}
    </>
  );
}
