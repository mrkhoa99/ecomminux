import Link from "next/link";
import { notFound } from "next/navigation";
import { Picture } from "../../../components/card.tsx";
import { AddToCart } from "../../../components/cart.tsx";
import { channel, shop } from "../../../components/shop.ts";

export default async function ProductPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  if (!/^\d{1,18}$/.test(id)) notFound();
  const { data, response } = await shop.GET("/v1/search/products/{id}", { params: { path: { id }, query: { channel } }, cache: "no-store" });
  if (response.status === 404) notFound();
  if (!data) throw new Error("the shop does not answer");
  return (
    <article className="one">
      <Picture image={data.image} name={data.name} />
      <div>
        <p>
          <Link href="/">All products</Link>
        </p>
        <h1>{data.name}</h1>
        <AddToCart product={data} />
      </div>
    </article>
  );
}
