import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import { CartCount } from "../components/cart.tsx";
import { Chat } from "../components/chat.tsx";
import { Providers } from "../components/providers.tsx";
import { channel, shop } from "../components/shop.ts";
import "./style.css";

/** Products and prices are those of now, and never of the moment of the build. */
export const dynamic = "force-dynamic";

async function nameOfShop() {
  const { data } = await shop.GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel } }, cache: "no-store" });
  return data?.name ?? "Shop";
}
export const generateMetadata = async (): Promise<Metadata> => ({ title: await nameOfShop() });

export default async function Layout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>
        <Providers>
          <header className="top">
            <Link href="/">{await nameOfShop()}</Link>
            <CartCount />
          </header>
          <main>{children}</main>
          <Chat />
        </Providers>
      </body>
    </html>
  );
}
