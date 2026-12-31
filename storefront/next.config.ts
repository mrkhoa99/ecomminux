import { join } from "node:path";
import type { NextConfig } from "next";

const shop = process.env["SHOP_ADDRESS"] ?? "http://127.0.0.1:4000";
const agent = process.env["AGENT_ADDRESS"] ?? "http://127.0.0.1:4200";

/** Browsers see one address for the website, the API and the agent, so no other website can ask in their name. */
export default {
  // The proxy in front compresses. Here, it would keep the words of the agent back.
  compress: false,
  poweredByHeader: false,
  devIndicators: false,
  // The client is a folder beside this one.
  turbopack: { root: join(import.meta.dirname, "..") },
  outputFileTracingRoot: join(import.meta.dirname, ".."),
  rewrites: async () => [
    { source: "/v1/:path*", destination: `${shop}/v1/:path*` },
    { source: "/files/:path*", destination: `${shop}/files/:path*` },
    { source: "/agent/:path*", destination: `${agent}/agent/:path*` },
  ],
} satisfies NextConfig;
