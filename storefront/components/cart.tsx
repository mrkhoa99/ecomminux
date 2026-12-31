"use client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { channel, mine, type Product, showMoney } from "./shop.ts";

const path = { channel };
export const cartKey = ["cart"];

export function CartCount() {
  const cart = useQuery({ queryKey: cartKey, queryFn: async () => (await (await mine()).GET("/v1/cart/channels/{channel}", { params: { path } })).data ?? { lines: [] } });
  const pieces = cart.data?.lines.reduce((sum, one) => sum + one.quantity, 0) ?? 0;
  return <span className="cart-count">{pieces === 1 ? "1 piece in your cart" : `${pieces} pieces in your cart`}</span>;
}

export function AddToCart({ product }: { product: Product }) {
  const queries = useQueryClient();
  const sold = product.variants.filter((one) => one.price);
  const [chosen, choose] = useState(sold[0]?.id ?? "");
  const add = useMutation({
    mutationFn: async () => {
      const { error } = await (await mine()).POST("/v1/cart/channels/{channel}/lines", { params: { path }, body: { variant: chosen, quantity: 1 } });
      if (error) throw new Error("not added");
    },
    onSuccess: () => queries.invalidateQueries({ queryKey: cartKey }),
  });
  const price = sold.find((one) => one.id === chosen)?.price;
  if (!price) return <p>This is not available at the moment.</p>;
  const label = (one: Product["variants"][number]) => Object.values(one.options).join(", ") || one.sku;
  return (
    <form
      className="buy"
      onSubmit={(event) => {
        event.preventDefault();
        add.mutate();
      }}
    >
      <p className="price large">{showMoney(price)}</p>
      {sold.length > 1 ? (
        <fieldset>
          <legend>{Object.keys(sold[0]?.options ?? {}).join(" and ") || "Variant"}</legend>
          {sold.map((one) => (
            <label key={one.id}>
              <input type="radio" name="variant" value={one.id} checked={one.id === chosen} onChange={() => choose(one.id)} />
              <span>{label(one)}</span>
            </label>
          ))}
        </fieldset>
      ) : null}
      <button type="submit" className="main" disabled={add.isPending}>
        Add to cart
      </button>
      <p role="status">{add.isSuccess ? "It is in your cart." : add.isError ? "That did not work. Try again." : ""}</p>
    </form>
  );
}
