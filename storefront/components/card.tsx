import Link from "next/link";
import { type Listed, showMoney } from "./shop.ts";

export function Picture({ image, name }: { image: { address: string; text?: string | null } | null; name: string }) {
  return image ? <img src={image.address} alt={image.text ?? name} loading="lazy" /> : <span className="no-picture" aria-hidden="true" />;
}

export function ProductCard({ product }: { product: Listed }) {
  return (
    <Link className="product" href={`/products/${product.id}`}>
      <Picture image={product.image} name={product.name} />
      <span className="name">{product.name}</span>
      <span className="price">{product.price ? `${product.price_varies ? "from " : ""}${showMoney(product.price)}` : "Not available"}</span>
    </Link>
  );
}
